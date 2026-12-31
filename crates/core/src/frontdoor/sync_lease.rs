use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use crate::frontdoor::sync::{
    fleet_chat_path, sync_thread_dir, validate_handoff_id, FLEET_CHATS_PREFIX,
};
use crate::unit::lease::{LeaseOutcome, LeaseStore, TreeEdit};
use crate::CoreError;

/// Summary of reconciling local and remote chat threads across a batch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BatchChatSyncReport {
    pub synced_threads: Vec<String>,
    pub local_updates: usize,
    pub remote_edits: Vec<TreeEdit>,
}

/// Discovers validated local thread IDs stored as `<data_dir>/threads/<handoff_id>.jsonl`.
///
/// Ignores dotfiles and non-`.jsonl` sidecars such as `.lock` files.
///
/// # Errors
/// Returns [`CoreError::Io`] on directory read failures or [`CoreError::Refused`] if a
/// `.jsonl` filename stem fails [`validate_handoff_id`].
pub fn discover_local_thread_ids(data_dir: &Path) -> Result<Vec<String>, CoreError> {
    let threads_dir = data_dir.join("threads");
    if !threads_dir.exists() {
        return Ok(Vec::new());
    }

    let mut ids = BTreeSet::new();
    let entries = fs::read_dir(&threads_dir).map_err(|e| CoreError::Io(e.to_string()))?;
    for entry in entries {
        let entry = entry.map_err(|e| CoreError::Io(e.to_string()))?;
        let file_type = entry
            .file_type()
            .map_err(|e| CoreError::Io(e.to_string()))?;
        if !file_type.is_file() {
            continue;
        }
        let name = entry.file_name();
        let Some(name_str) = name.to_str() else {
            continue;
        };
        if name_str.starts_with('.') {
            continue;
        }
        let Some(stem) = name_str.strip_suffix(".jsonl") else {
            continue;
        };
        validate_handoff_id(stem)?;
        ids.insert(stem.to_string());
    }

    Ok(ids.into_iter().collect())
}

/// Plans bidirectional reconciliation for all local threads and all entries in `remote_files`.
///
/// Keys in `remote_files` may be either bare `handoff_id` values or `"chats/<handoff_id>.jsonl"`.
/// Invalid keys or duplicate canonical IDs are refused.
///
/// # Errors
/// Returns [`CoreError::Refused`] on invalid or duplicate keys, or any error from
/// [`discover_local_thread_ids`] / [`sync_thread_dir`].
pub fn plan_all_threads_sync(
    data_dir: &Path,
    remote_files: &BTreeMap<String, Vec<u8>>,
) -> Result<BatchChatSyncReport, CoreError> {
    let mut normalized_remote: BTreeMap<String, &[u8]> = BTreeMap::new();
    for (key, bytes) in remote_files {
        let id = normalize_remote_key(key)?;
        if normalized_remote
            .insert(id.clone(), bytes.as_slice())
            .is_some()
        {
            return Err(CoreError::Refused(format!(
                "duplicate canonical chat thread id {id:?} in remote_files"
            )));
        }
    }

    let mut all_ids = BTreeSet::new();
    for id in discover_local_thread_ids(data_dir)? {
        all_ids.insert(id);
    }
    for id in normalized_remote.keys() {
        all_ids.insert(id.clone());
    }

    let mut synced_threads = Vec::with_capacity(all_ids.len());
    let mut local_updates = 0usize;
    let mut remote_edits = Vec::new();

    for id in all_ids {
        let remote_bytes = normalized_remote.get(&id).copied();
        let plan = sync_thread_dir(data_dir, &id, remote_bytes)?;
        if plan.local_changed {
            local_updates += 1;
        }
        if let Some(edit) = plan.remote_edit {
            remote_edits.push(edit);
        }
        synced_threads.push(id);
    }

    Ok(BatchChatSyncReport {
        synced_threads,
        local_updates,
        remote_edits,
    })
}

/// Fetches remote chat blobs from `lease`, reconciles all local and known remote threads,
/// and commits any resulting remote edits in a single leased transaction.
///
/// # Errors
/// Returns any validation, I/O, or lease transaction error.
pub fn publish_threads_with_lease(
    data_dir: &Path,
    lease: &LeaseStore,
    known_remote_ids: &[String],
    tx_token: Option<&str>,
) -> Result<(BatchChatSyncReport, Option<LeaseOutcome>), CoreError> {
    let mut all_ids = BTreeSet::new();
    for id in discover_local_thread_ids(data_dir)? {
        all_ids.insert(id);
    }
    for raw_id in known_remote_ids {
        let norm = normalize_remote_key(raw_id)?;
        all_ids.insert(norm);
    }

    let mut remote_files = BTreeMap::new();
    for id in &all_ids {
        let path = fleet_chat_path(id)?;
        if let Some((_sha, bytes)) = lease.read_file(&path)? {
            remote_files.insert(id.clone(), bytes);
        }
    }

    let report = plan_all_threads_sync(data_dir, &remote_files)?;
    if report.remote_edits.is_empty() {
        return Ok((report, None));
    }

    let outcome = lease.transact(
        &report.remote_edits,
        "chat-sync: reconcile threads",
        tx_token,
    )?;
    Ok((report, Some(outcome)))
}

fn normalize_remote_key(key: &str) -> Result<String, CoreError> {
    if let Some(rest) = key
        .strip_prefix(FLEET_CHATS_PREFIX)
        .and_then(|s| s.strip_prefix('/'))
    {
        let stem = rest.strip_suffix(".jsonl").ok_or_else(|| {
            CoreError::Refused(format!("remote chat path {key:?} must end with '.jsonl'"))
        })?;
        validate_handoff_id(stem)?;
        return Ok(stem.to_string());
    }
    if key.contains('/') || key.contains('\\') {
        return Err(CoreError::Refused(format!(
            "invalid remote chat key {key:?}"
        )));
    }
    validate_handoff_id(key)?;
    Ok(key.to_string())
}
