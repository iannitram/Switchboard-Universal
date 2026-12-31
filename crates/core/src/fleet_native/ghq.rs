//! Native throttled GitHub create queue (Wave 50, `fleet-rust-ghq-throttle`, `GH-4`).

use crate::clock::UnixSeconds;
use crate::lock::FileLock;
use crate::state_file;
use crate::CoreError;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

const LOCK_WAIT: Duration = Duration::from_secs(10);
const DEFAULT_RATE_LIMIT_RETRY_SECS: i64 = 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GhqKind {
    Issue,
    Comment,
    Label,
    Milestone,
    PullRequest,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GhqItem {
    pub key: String,
    pub kind: GhqKind,
    pub repo: String,
    pub payload: Value,
    pub queued_at: UnixSeconds,
    pub attempts: u32,
    pub next_attempt_at: UnixSeconds,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GhqState {
    pub last_dispatched_at: Option<UnixSeconds>,
    pub pending: Vec<GhqItem>,
    pub completed_keys: BTreeSet<String>,
}

/// File-backed idempotent, throttled create queue at `<state_dir>/ghq/queue.json`.
pub struct GhqStore {
    path: PathBuf,
}

impl GhqStore {
    #[must_use]
    pub fn new(state_dir: &Path) -> Self {
        Self {
            path: state_dir.join("ghq").join("queue.json"),
        }
    }

    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn load(&self) -> Result<GhqState, CoreError> {
        if !self.path.exists() {
            return Ok(GhqState::default());
        }
        state_file::load(&self.path)
    }

    pub fn enqueue_keyed(
        &self,
        key: &str,
        kind: GhqKind,
        repo: &str,
        payload: Value,
        min_spacing_secs: i64,
        now: UnixSeconds,
    ) -> Result<bool, CoreError> {
        validate_key(key)?;
        validate_repo(repo)?;
        self.ensure_parent()?;
        let _lock = FileLock::take(&self.path, LOCK_WAIT)?;
        let mut state = self.load_unlocked()?;

        if state.completed_keys.contains(key) || state.pending.iter().any(|i| i.key == key) {
            return Ok(false);
        }

        let spacing = min_spacing_secs.max(1);
        let mut next_at = now;
        if let Some(last) = state.last_dispatched_at {
            next_at = next_at.max(last.saturating_add(spacing));
        }
        if let Some(max_p) = state.pending.iter().map(|i| i.next_attempt_at).max() {
            next_at = next_at.max(max_p.saturating_add(spacing));
        }

        state.pending.push(GhqItem {
            key: key.to_string(),
            kind,
            repo: repo.to_string(),
            payload,
            queued_at: now,
            attempts: 0,
            next_attempt_at: next_at,
        });
        sort_pending(&mut state.pending);
        state_file::save(&self.path, &state)?;
        Ok(true)
    }

    pub fn claim_due(&self, now: UnixSeconds) -> Result<Option<GhqItem>, CoreError> {
        self.ensure_parent()?;
        let _lock = FileLock::take(&self.path, LOCK_WAIT)?;
        let state = self.load_unlocked()?;
        Ok(state
            .pending
            .into_iter()
            .filter(|i| i.next_attempt_at <= now)
            .min_by(|a, b| {
                (a.next_attempt_at, a.queued_at, &a.key).cmp(&(
                    b.next_attempt_at,
                    b.queued_at,
                    &b.key,
                ))
            }))
    }

    pub fn mark_completed(&self, key: &str, now: UnixSeconds) -> Result<bool, CoreError> {
        validate_key(key)?;
        self.ensure_parent()?;
        let _lock = FileLock::take(&self.path, LOCK_WAIT)?;
        let mut state = self.load_unlocked()?;
        let before = state.pending.len();
        state.pending.retain(|i| i.key != key);
        let removed = state.pending.len() != before;
        if removed {
            state.completed_keys.insert(key.to_string());
            state.last_dispatched_at =
                Some(state.last_dispatched_at.map_or(now, |prev| prev.max(now)));
            state_file::save(&self.path, &state)?;
        }
        Ok(removed)
    }

    pub fn requeue_rate_limited(
        &self,
        key: &str,
        retry_after_secs: Option<i64>,
        now: UnixSeconds,
    ) -> Result<UnixSeconds, CoreError> {
        validate_key(key)?;
        self.ensure_parent()?;
        let _lock = FileLock::take(&self.path, LOCK_WAIT)?;
        let mut state = self.load_unlocked()?;
        let delay = retry_after_secs
            .unwrap_or(DEFAULT_RATE_LIMIT_RETRY_SECS)
            .max(DEFAULT_RATE_LIMIT_RETRY_SECS);
        let new_next = now.saturating_add(delay);

        let item = state
            .pending
            .iter_mut()
            .find(|i| i.key == key)
            .ok_or_else(|| CoreError::Refused(format!("ghq item `{key}` not found")))?;
        item.attempts = item.attempts.saturating_add(1);
        item.next_attempt_at = new_next;

        sort_pending(&mut state.pending);
        for i in 1..state.pending.len() {
            let prev = state.pending[i - 1].next_attempt_at;
            if state.pending[i].next_attempt_at <= prev {
                state.pending[i].next_attempt_at = prev.saturating_add(1);
            }
        }
        let final_next = state
            .pending
            .iter()
            .find(|i| i.key == key)
            .map_or(new_next, |i| i.next_attempt_at);
        state_file::save(&self.path, &state)?;
        Ok(final_next)
    }

    fn ensure_parent(&self) -> Result<(), CoreError> {
        if let Some(p) = self.path.parent() {
            std::fs::create_dir_all(p)
                .map_err(|e| CoreError::Io(format!("create {}: {e}", p.display())))?;
        }
        Ok(())
    }

    fn load_unlocked(&self) -> Result<GhqState, CoreError> {
        if !self.path.exists() {
            return Ok(GhqState::default());
        }
        state_file::load(&self.path)
    }
}

fn sort_pending(pending: &mut [GhqItem]) {
    pending.sort_by(|a, b| {
        (a.next_attempt_at, a.queued_at, &a.key).cmp(&(b.next_attempt_at, b.queued_at, &b.key))
    });
}

fn validate_key(key: &str) -> Result<(), CoreError> {
    if key.is_empty() || key.trim() != key || key.chars().any(char::is_control) {
        return Err(CoreError::Refused("invalid ghq key".into()));
    }
    Ok(())
}

fn valid_repo_segment(seg: &str) -> bool {
    !seg.is_empty()
        && !matches!(seg, "." | "..")
        && !seg.starts_with('-')
        && seg
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

fn validate_repo(repo: &str) -> Result<(), CoreError> {
    let mut parts = repo.split('/');
    let owner = parts.next().unwrap_or("");
    let name = parts.next().unwrap_or("");
    if parts.next().is_some() || !valid_repo_segment(owner) || !valid_repo_segment(name) {
        return Err(CoreError::Refused(format!(
            "invalid repo `{repo}`: expected `owner/name`"
        )));
    }
    Ok(())
}
