//! ADR 0001 commandless `fleet-state` wake-outbox publisher and remote wake consumer.
//!
//! Synchronizes local [`RelayOutboxState`] pending entries to `wakes/<machine>.json`
//! on `fleet-state` via [`LeaseStore::transact`], validates every inner [`WakePing`]
//! strictly through [`parse_wake_ping`] (rejecting command-bearing payloads), and
//! emits deletion edits when a target machine accepts a fresh wake ping.

use std::collections::BTreeMap;

use crate::abilities::canon_machine;
use crate::clock::UnixSeconds;
use crate::relay::{parse_wake_ping, WakeInbox};
use crate::relay_outbox::{PendingWake, RelayOutboxState, RelayOutboxStore};
use crate::unit::lease::{LeaseOutcome, LeaseStore, TreeEdit};
use crate::CoreError;

/// Directory prefix inside `fleet-state` storing per-machine wake JSON blobs.
pub const FLEET_WAKES_PREFIX: &str = "wakes";

fn validate_machine_token(machine: &str) -> Result<String, CoreError> {
    let trimmed = machine.trim();
    if trimmed.is_empty()
        || trimmed != machine
        || trimmed == "."
        || trimmed.contains("..")
        || trimmed.contains('/')
        || trimmed.contains('\\')
        || trimmed.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return Err(CoreError::Refused(format!(
            "invalid wake machine token '{machine}'"
        )));
    }
    let canon = canon_machine(trimmed);
    if canon.trim().is_empty() || canon.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(CoreError::Refused(format!(
            "invalid canonical machine for '{machine}'"
        )));
    }
    Ok(canon)
}

/// Returns the canonical `fleet-state` wake blob path (`wakes/<canon>.json`).
pub fn fleet_wake_path(machine: &str) -> Result<String, CoreError> {
    let canon = validate_machine_token(machine)?;
    Ok(format!("{FLEET_WAKES_PREFIX}/{canon}.json"))
}

fn parse_wake_key_machine(key: &str) -> Result<String, CoreError> {
    let prefix = format!("{FLEET_WAKES_PREFIX}/");
    let raw = if let Some(rest) = key.strip_prefix(&prefix) {
        rest.strip_suffix(".json")
            .ok_or_else(|| CoreError::Refused(format!("wake path '{key}' must end with '.json'")))?
    } else {
        key
    };
    validate_machine_token(raw)
}

fn validate_pending_wake_invariants(pending: &PendingWake) -> Result<(), CoreError> {
    if pending.coalesced_count == 0 {
        return Err(CoreError::Refused(
            "wake payload coalesced_count must be at least 1".to_string(),
        ));
    }
    if pending.first_queued_at > pending.last_queued_at {
        return Err(CoreError::Refused(format!(
            "wake payload has first_queued_at ({}) > last_queued_at ({})",
            pending.first_queued_at, pending.last_queued_at
        )));
    }
    Ok(())
}

fn parse_and_validate_pending_wake(
    bytes: &[u8],
    expected_machine: &str,
) -> Result<PendingWake, CoreError> {
    let raw_str = std::str::from_utf8(bytes)
        .map_err(|e| CoreError::Refused(format!("wake payload is not valid UTF-8: {e}")))?;
    let val: serde_json::Value = serde_json::from_str(raw_str)
        .map_err(|e| CoreError::Refused(format!("invalid wake JSON: {e}")))?;
    let obj = val
        .as_object()
        .ok_or_else(|| CoreError::Refused("wake payload must be a JSON object".to_string()))?;
    for key in obj.keys() {
        if !matches!(
            key.as_str(),
            "target_machine" | "ping" | "coalesced_count" | "first_queued_at" | "last_queued_at"
        ) {
            return Err(CoreError::Refused(format!(
                "wake payload contains disallowed field '{key}'"
            )));
        }
    }
    let ping_val = obj.get("ping").ok_or_else(|| {
        CoreError::Refused("wake payload missing required 'ping' object".to_string())
    })?;
    let ping_str = serde_json::to_string(ping_val)
        .map_err(|e| CoreError::Refused(format!("re-encode wake ping: {e}")))?;
    let verified_ping = parse_wake_ping(&ping_str)?;

    let mut pending: PendingWake = serde_json::from_value(val)
        .map_err(|e| CoreError::Refused(format!("invalid PendingWake payload: {e}")))?;
    let canon_target = validate_machine_token(&pending.target_machine)?;
    if canon_target != expected_machine {
        return Err(CoreError::Refused(format!(
            "wake payload targets '{canon_target}' but key is for '{expected_machine}'"
        )));
    }
    validate_pending_wake_invariants(&pending)?;
    pending.target_machine = canon_target;
    pending.ping = verified_ping;
    Ok(pending)
}

fn validate_pending_wake(
    pending: &PendingWake,
    expected_machine: &str,
) -> Result<Vec<u8>, CoreError> {
    let canon_target = validate_machine_token(&pending.target_machine)?;
    if canon_target != expected_machine {
        return Err(CoreError::Refused(format!(
            "outbox wake entry targets '{canon_target}' under key '{expected_machine}'"
        )));
    }
    validate_pending_wake_invariants(pending)?;
    let ping_str = serde_json::to_string(&pending.ping)
        .map_err(|e| CoreError::Refused(format!("serialize wake ping: {e}")))?;
    let verified_ping = parse_wake_ping(&ping_str)?;
    let normalized = PendingWake {
        target_machine: canon_target,
        ping: verified_ping,
        coalesced_count: pending.coalesced_count,
        first_queued_at: pending.first_queued_at,
        last_queued_at: pending.last_queued_at,
    };
    serde_json::to_vec_pretty(&normalized)
        .map_err(|e| CoreError::Parse(format!("serialize PendingWake: {e}")))
}

/// Computes deterministic [`TreeEdit`] upserts and deletions reconciling `outbox` against
/// `remote_wakes`.
///
/// Validates every key in `remote_wakes` (accepting `"wakes/<machine>.json"` or `"<machine>"`),
/// rejects duplicate canonical machines, validates every payload's inner `WakePing` through
/// [`parse_wake_ping`] (ADR 0001 commandless enforcement), and emits:
/// - [`TreeEdit::Upsert`] for pending wakes whose remote blob is missing or differs
/// - [`TreeEdit::DeleteIfPresent`] for remote wakes no longer present in `outbox.pending`
pub fn plan_outbox_wake_edits(
    outbox: &RelayOutboxState,
    remote_wakes: &BTreeMap<String, Vec<u8>>,
) -> Result<Vec<TreeEdit>, CoreError> {
    let mut remote_by_machine: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    for (key, bytes) in remote_wakes {
        let canon = parse_wake_key_machine(key)?;
        if remote_by_machine.contains_key(&canon) {
            return Err(CoreError::Refused(format!(
                "duplicate canonical machine '{canon}' in remote_wakes"
            )));
        }
        let _ = parse_and_validate_pending_wake(bytes, &canon)?;
        remote_by_machine.insert(canon, bytes.clone());
    }

    let mut desired_by_machine: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    for (key, pending) in &outbox.pending {
        let canon = validate_machine_token(key)?;
        if desired_by_machine.contains_key(&canon) {
            return Err(CoreError::Refused(format!(
                "duplicate canonical machine '{canon}' in outbox"
            )));
        }
        let content = validate_pending_wake(pending, &canon)?;
        desired_by_machine.insert(canon, content);
    }

    let mut edits = Vec::new();
    for (machine, content) in &desired_by_machine {
        let unchanged = remote_by_machine
            .get(machine)
            .is_some_and(|existing| existing == content);
        if !unchanged {
            edits.push(TreeEdit::Upsert {
                path: format!("{FLEET_WAKES_PREFIX}/{machine}.json"),
                content: content.clone(),
            });
        }
    }

    for (machine, remote_bytes) in &remote_by_machine {
        if !desired_by_machine.contains_key(machine) {
            edits.push(TreeEdit::DeleteIfPresent {
                path: format!("{FLEET_WAKES_PREFIX}/{machine}.json"),
                expected: Some(remote_bytes.clone()),
            });
        }
    }

    Ok(edits)
}

/// Loads `outbox_store`, plans `fleet-state` wake edits against `remote_wakes`, and commits
/// them via [`LeaseStore::transact`] when non-empty.
pub fn publish_outbox_wakes(
    outbox_store: &RelayOutboxStore,
    lease_store: &LeaseStore,
    remote_wakes: &BTreeMap<String, Vec<u8>>,
    holder: &str,
    commit_msg: &str,
) -> Result<(Vec<TreeEdit>, Option<LeaseOutcome>), CoreError> {
    let outbox = outbox_store.load()?;
    let edits = plan_outbox_wake_edits(&outbox, remote_wakes)?;
    if edits.is_empty() {
        return Ok((edits, None));
    }
    let outcome = lease_store.transact(&edits, commit_msg, Some(holder))?;
    Ok((edits, Some(outcome)))
}

/// Consumes a remote wake entry targeted at `machine` through `inbox`.
///
/// If a valid fresh wake ping is accepted by `inbox`, returns `Some((pending, delete_edit))`
/// where `delete_edit` is a [`TreeEdit::DeleteIfPresent`] acknowledging/clearing the wake blob.
/// Returns `Ok(None)` when no entry exists for `machine` or when the nonce is a replay.
pub fn consume_machine_wake(
    machine: &str,
    remote_wakes: &BTreeMap<String, Vec<u8>>,
    inbox: &mut WakeInbox,
    now: UnixSeconds,
) -> Result<Option<(PendingWake, TreeEdit)>, CoreError> {
    let canon = validate_machine_token(machine)?;
    let mut matched: Option<&Vec<u8>> = None;
    for (key, bytes) in remote_wakes {
        let key_canon = parse_wake_key_machine(key)?;
        if key_canon == canon {
            if matched.is_some() {
                return Err(CoreError::Refused(format!(
                    "duplicate canonical wake entry for machine '{canon}'"
                )));
            }
            matched = Some(bytes);
        }
    }

    let Some(bytes) = matched else {
        return Ok(None);
    };

    let pending = parse_and_validate_pending_wake(bytes, &canon)?;
    let accepted = inbox.accept(&pending.ping, now)?;
    if !accepted {
        return Ok(None);
    }

    let edit = TreeEdit::DeleteIfPresent {
        path: fleet_wake_path(&canon)?,
        expected: Some(bytes.clone()),
    };
    Ok(Some((pending, edit)))
}
