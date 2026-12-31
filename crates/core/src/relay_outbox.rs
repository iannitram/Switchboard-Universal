//! Commandless ADR 0001 wake-ping outbox and per-machine burst coalescer.
//!
//! Routes wake pings to the best eligible live machine using active
//! [`MachineLoadout`] records, coalesces repeated wakes aimed at the same
//! target machine inside a cooldown window, and persists state atomically
//! behind [`FileLock`].

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::abilities::canon_machine;
use crate::clock::UnixSeconds;
use crate::loadouts::{match_machines_for_needs, MachineLoadout};
use crate::lock::FileLock;
use crate::relay::{parse_wake_ping, WakePing};
use crate::state_file::{load, save};
use crate::CoreError;

const LOCK_WAIT: Duration = Duration::from_secs(10);
const LOCK_HOLDER: &str = "relay wake outbox";

/// Wrapper carrying routing and coalescing metadata around a strict
/// commandless ADR 0001 [`WakePing`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingWake {
    pub target_machine: String,
    pub ping: WakePing,
    pub coalesced_count: u32,
    pub first_queued_at: UnixSeconds,
    pub last_queued_at: UnixSeconds,
}

/// Persisted state for the per-machine wake-ping outbox.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RelayOutboxState {
    pub next_seq: u64,
    pub pending: BTreeMap<String, PendingWake>,
}

/// Outcome of planning or enqueueing a wake ping for a set of loadout needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EnqueueOutcome {
    Emitted(PendingWake),
    Coalesced(PendingWake),
    NoEligibleTarget,
}

fn validate_machine_token(label: &str, token: &str) -> Result<String, CoreError> {
    let trimmed = token.trim();
    if trimmed.is_empty() {
        return Err(CoreError::Refused(format!("{label} must not be empty")));
    }
    if trimmed.contains('/')
        || trimmed.contains('\\')
        || trimmed.contains("..")
        || trimmed.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return Err(CoreError::Refused(format!(
            "{label} contains invalid characters: {trimmed}"
        )));
    }
    Ok(canon_machine(trimmed))
}

fn validate_nonce(nonce: &str) -> Result<&str, CoreError> {
    if nonce.is_empty() || nonce != nonce.trim() {
        return Err(CoreError::Refused(
            "nonce must be non-empty without surrounding whitespace".to_string(),
        ));
    }
    if nonce.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(CoreError::Refused(
            "nonce must not contain whitespace or control characters".to_string(),
        ));
    }
    Ok(nonce)
}

/// Plans a commandless wake ping for the best eligible live target matching
/// `needs`, coalescing bursts for the same target inside `cooldown_seconds`.
pub fn plan_wake_for_needs(
    state: &mut RelayOutboxState,
    records: &[MachineLoadout],
    sender: &str,
    needs: &[String],
    never_on: &[String],
    cooldown_seconds: i64,
    now: UnixSeconds,
) -> Result<EnqueueOutcome, CoreError> {
    let sender_canon = validate_machine_token("sender", sender)?;
    if cooldown_seconds < 0 {
        return Err(CoreError::Refused(
            "cooldown_seconds must be non-negative".to_string(),
        ));
    }
    if now < 0 {
        return Err(CoreError::Refused("now must be non-negative".to_string()));
    }

    let mut excluded = Vec::with_capacity(never_on.len().saturating_add(1));
    excluded.push(sender_canon.clone());
    for entry in never_on {
        if entry.trim().is_empty() || entry.chars().any(char::is_control) {
            return Err(CoreError::Refused(
                "never_on entry must be non-empty without control characters".to_string(),
            ));
        }
        excluded.push(entry.clone());
    }

    let matched = match_machines_for_needs(records, needs, &excluded, now);
    let Some(best) = matched.first() else {
        return Ok(EnqueueOutcome::NoEligibleTarget);
    };
    let target = validate_machine_token("target_machine", &best.machine)?;

    if let Some(existing) = state.pending.get_mut(&target) {
        if now < existing.last_queued_at {
            return Err(CoreError::Refused(format!(
                "backward clock skew for target {target}: now={now} < last_queued_at={}",
                existing.last_queued_at
            )));
        }
        if now.saturating_sub(existing.last_queued_at) < cooldown_seconds {
            existing.coalesced_count = existing.coalesced_count.saturating_add(1);
            existing.last_queued_at = now;
            return Ok(EnqueueOutcome::Coalesced(existing.clone()));
        }
    }

    let seq = state.next_seq;
    state.next_seq = state.next_seq.saturating_add(1);
    let ping = WakePing {
        sender: sender_canon.clone(),
        sent_at: now,
        nonce: format!("wake-{sender_canon}-{target}-{now}-{seq}"),
    };
    let encoded = serde_json::to_string(&ping)
        .map_err(|err| CoreError::Parse(format!("serialize wake ping: {err}")))?;
    let verified = parse_wake_ping(&encoded)?;

    let wake = PendingWake {
        target_machine: target.clone(),
        ping: verified,
        coalesced_count: 1,
        first_queued_at: now,
        last_queued_at: now,
    };
    state.pending.insert(target, wake.clone());
    Ok(EnqueueOutcome::Emitted(wake))
}

impl RelayOutboxState {
    pub fn acknowledge(&mut self, target_machine: &str, nonce: &str) -> Result<bool, CoreError> {
        let target = validate_machine_token("target_machine", target_machine)?;
        let expected_nonce = validate_nonce(nonce)?;
        let matches = self
            .pending
            .get(&target)
            .is_some_and(|entry| entry.ping.nonce == expected_nonce);
        if matches {
            self.pending.remove(&target);
            Ok(true)
        } else {
            Ok(false)
        }
    }

    pub fn prune_expired(
        &mut self,
        now: UnixSeconds,
        ttl_seconds: i64,
    ) -> Result<usize, CoreError> {
        if now < 0 {
            return Err(CoreError::Refused("now must be non-negative".to_string()));
        }
        if ttl_seconds <= 0 {
            return Err(CoreError::Refused(
                "ttl_seconds must be positive".to_string(),
            ));
        }
        let before = self.pending.len();
        self.pending
            .retain(|_, entry| now.saturating_sub(entry.last_queued_at) < ttl_seconds);
        Ok(before.saturating_sub(self.pending.len()))
    }
}

#[derive(Debug, Clone)]
pub struct RelayOutboxStore {
    path: PathBuf,
}

impl RelayOutboxStore {
    #[must_use]
    pub fn new(data_dir: &Path) -> Self {
        Self {
            path: data_dir.join("relay").join("outbox.json"),
        }
    }

    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    fn ensure_parent(&self) -> Result<(), CoreError> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)
                .map_err(|err| CoreError::Io(format!("create outbox dir: {err}")))?;
        }
        Ok(())
    }

    fn load_unlocked(&self) -> Result<RelayOutboxState, CoreError> {
        if !self.path.exists() {
            return Ok(RelayOutboxState::default());
        }
        load(&self.path)
    }

    pub fn load(&self) -> Result<RelayOutboxState, CoreError> {
        self.ensure_parent()?;
        let _lock = FileLock::take_for(&self.path, LOCK_WAIT, LOCK_HOLDER)?;
        self.load_unlocked()
    }

    pub fn enqueue_for_needs(
        &self,
        records: &[MachineLoadout],
        sender: &str,
        needs: &[String],
        never_on: &[String],
        cooldown_seconds: i64,
        now: UnixSeconds,
    ) -> Result<EnqueueOutcome, CoreError> {
        self.ensure_parent()?;
        let _lock = FileLock::take_for(&self.path, LOCK_WAIT, LOCK_HOLDER)?;
        let mut state = self.load_unlocked()?;
        let outcome = plan_wake_for_needs(
            &mut state,
            records,
            sender,
            needs,
            never_on,
            cooldown_seconds,
            now,
        )?;
        if !matches!(outcome, EnqueueOutcome::NoEligibleTarget) {
            save(&self.path, &state)?;
        }
        Ok(outcome)
    }

    pub fn acknowledge(&self, target_machine: &str, nonce: &str) -> Result<bool, CoreError> {
        self.ensure_parent()?;
        let _lock = FileLock::take_for(&self.path, LOCK_WAIT, LOCK_HOLDER)?;
        let mut state = self.load_unlocked()?;
        let removed = state.acknowledge(target_machine, nonce)?;
        if removed {
            save(&self.path, &state)?;
        }
        Ok(removed)
    }

    pub fn prune_expired(&self, now: UnixSeconds, ttl_seconds: i64) -> Result<usize, CoreError> {
        self.ensure_parent()?;
        let _lock = FileLock::take_for(&self.path, LOCK_WAIT, LOCK_HOLDER)?;
        let mut state = self.load_unlocked()?;
        let dropped = state.prune_expired(now, ttl_seconds)?;
        if dropped > 0 {
            save(&self.path, &state)?;
        }
        Ok(dropped)
    }
}
