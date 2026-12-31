//! Chat thread synchronization over `fleet-state` (`chats/<handoff_id>.jsonl`).

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

use crate::frontdoor::thread::THREAD_LOCK_WAIT;
use crate::joblog::JobRow;
use crate::line_file;
use crate::lock::FileLock;
use crate::unit::lease::TreeEdit;
use crate::CoreError;

/// Directory prefix inside `fleet-state` storing synchronized chat threads.
pub const FLEET_CHATS_PREFIX: &str = "chats";

/// Characters disallowed in cross-platform thread filenames.
const FORBIDDEN_ID_CHARS: &[char] = &['/', '\\', ':', '*', '?', '"', '<', '>', '|'];

/// Validate a `handoff_id` against cross-platform filename and traversal rules.
pub fn validate_handoff_id(handoff_id: &str) -> Result<(), CoreError> {
    if handoff_id.is_empty() {
        return Err(CoreError::Refused(
            "handoff_id must not be empty".to_owned(),
        ));
    }
    if handoff_id.contains("..") {
        return Err(CoreError::Refused(format!(
            "handoff_id '{handoff_id}' must not contain '..'"
        )));
    }
    if handoff_id.chars().any(char::is_control) {
        return Err(CoreError::Refused(format!(
            "handoff_id '{handoff_id}' must not contain control characters"
        )));
    }
    if handoff_id
        .chars()
        .any(|ch| FORBIDDEN_ID_CHARS.contains(&ch))
    {
        return Err(CoreError::Refused(format!(
            "handoff_id '{handoff_id}' contains a forbidden path character"
        )));
    }
    Ok(())
}

/// Return the canonical `fleet-state` path for a synchronized chat thread.
pub fn fleet_chat_path(handoff_id: &str) -> Result<String, CoreError> {
    validate_handoff_id(handoff_id)?;
    Ok(format!("{FLEET_CHATS_PREFIX}/{handoff_id}.jsonl"))
}

/// Parse newline-delimited `JobRow` records from UTF-8 JSONL bytes.
pub fn parse_thread_jsonl(handoff_id: &str, bytes: &[u8]) -> Result<Vec<JobRow>, CoreError> {
    validate_handoff_id(handoff_id)?;
    let text = std::str::from_utf8(bytes).map_err(|err| {
        CoreError::Parse(format!("thread '{handoff_id}' is not valid UTF-8: {err}"))
    })?;

    let mut rows = Vec::new();
    for (index, raw_line) in text.lines().enumerate() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        let row: JobRow = serde_json::from_str(line).map_err(|err| {
            CoreError::Parse(format!(
                "thread '{handoff_id}' line {} failed to parse as JobRow: {err}",
                index + 1
            ))
        })?;
        rows.push(row);
    }
    Ok(rows)
}

/// Encode `JobRow` records as newline-terminated UTF-8 JSONL bytes.
pub fn encode_thread_jsonl(rows: &[JobRow]) -> Result<Vec<u8>, CoreError> {
    let mut out = String::new();
    for row in rows {
        let line = serde_json::to_string(row)
            .map_err(|err| CoreError::Parse(format!("failed to encode JobRow as JSON: {err}")))?;
        out.push_str(&line);
        out.push('\n');
    }
    Ok(out.into_bytes())
}

/// Deterministically merge local and remote views of a chat thread.
///
/// Remote rows form the canonical published order. For rows carrying an `id`,
/// a differing local row with the same `id` replaces the remote row in place
/// (preserving upsert updates such as turn re-ratings). Local rows whose `id`
/// does not appear in `remote` are appended in local order. Rows without an
/// `id` are deduplicated by exact structural equality (`PartialEq`).
pub fn merge_thread_rows(local: &[JobRow], remote: &[JobRow]) -> Vec<JobRow> {
    let mut local_by_id: HashMap<&str, &JobRow> = HashMap::new();
    for row in local {
        if let Some(id) = row.id.as_deref() {
            local_by_id.insert(id, row);
        }
    }

    let mut merged = Vec::with_capacity(remote.len().saturating_add(local.len()));
    let mut seen_ids: HashSet<&str> = HashSet::new();

    for remote_row in remote {
        if let Some(id) = remote_row.id.as_deref() {
            seen_ids.insert(id);
            if let Some(local_row) = local_by_id.get(id) {
                if *local_row != remote_row {
                    merged.push((*local_row).clone());
                } else {
                    merged.push(remote_row.clone());
                }
            } else {
                merged.push(remote_row.clone());
            }
        } else {
            merged.push(remote_row.clone());
        }
    }

    for local_row in local {
        if let Some(id) = local_row.id.as_deref() {
            if seen_ids.insert(id) {
                let latest = local_by_id.get(id).copied().unwrap_or(local_row);
                merged.push(latest.clone());
            }
        } else if !merged.iter().any(|existing| existing == local_row) {
            merged.push(local_row.clone());
        }
    }

    merged
}

/// Result of reconciling a local thread store entry with remote `fleet-state` bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThreadSyncPlan {
    /// Thread identifier that was reconciled.
    pub handoff_id: String,
    /// Total number of rows after merging local and remote views.
    pub merged_rows: usize,
    /// Whether the local JSONL file was rewritten.
    pub local_changed: bool,
    /// Optional `fleet-state` upsert edit when remote needs the merged state.
    pub remote_edit: Option<TreeEdit>,
}

/// Reconcile `<data_dir>/threads/<handoff_id>.jsonl` with optional remote JSONL bytes.
pub fn sync_thread_dir(
    data_dir: &Path,
    handoff_id: &str,
    remote_jsonl: Option<&[u8]>,
) -> Result<ThreadSyncPlan, CoreError> {
    validate_handoff_id(handoff_id)?;
    let remote = match remote_jsonl {
        Some(bytes) => parse_thread_jsonl(handoff_id, bytes)?,
        None => Vec::new(),
    };

    let threads_dir = data_dir.join("threads");
    let thread_path = threads_dir.join(format!("{handoff_id}.jsonl"));
    if !thread_path.exists() && remote.is_empty() {
        return Ok(ThreadSyncPlan {
            handoff_id: handoff_id.to_owned(),
            merged_rows: 0,
            local_changed: false,
            remote_edit: None,
        });
    }

    fs::create_dir_all(&threads_dir).map_err(|err| {
        CoreError::Io(format!(
            "failed to create threads dir '{}': {err}",
            threads_dir.display()
        ))
    })?;
    let _lock = FileLock::take(&thread_path, THREAD_LOCK_WAIT)?;
    let local = match fs::read(&thread_path) {
        Ok(bytes) => parse_thread_jsonl(handoff_id, &bytes)?,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(err) => {
            return Err(CoreError::Io(format!(
                "failed to read thread '{}': {err}",
                thread_path.display()
            )))
        }
    };

    let merged = merge_thread_rows(&local, &remote);
    let local_changed = merged != local && !merged.is_empty();

    if local_changed {
        let lines: Vec<String> = merged
            .iter()
            .map(serde_json::to_string)
            .collect::<Result<_, _>>()
            .map_err(|err| CoreError::Parse(format!("failed to encode merged JobRow: {err}")))?;
        line_file::rewrite(&thread_path, &lines)?;
    }

    let remote_edit = if !merged.is_empty() && merged != remote {
        Some(TreeEdit::Upsert {
            path: fleet_chat_path(handoff_id)?,
            content: encode_thread_jsonl(&merged)?,
        })
    } else {
        None
    };

    Ok(ThreadSyncPlan {
        handoff_id: handoff_id.to_owned(),
        merged_rows: merged.len(),
        local_changed,
        remote_edit,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fleet_path_rejects_invalid_ids() {
        assert!(validate_handoff_id("").is_err());
        assert!(validate_handoff_id("../secret").is_err());
        assert!(validate_handoff_id("a/b").is_err());
        assert!(validate_handoff_id("a\\b").is_err());
        assert!(validate_handoff_id("C:bad").is_err());
        assert!(validate_handoff_id("line\nbreak").is_err());
        assert_eq!(
            fleet_chat_path("thread-001").ok().as_deref(),
            Some("chats/thread-001.jsonl")
        );
    }

    #[test]
    fn jsonl_round_trip_skips_blank_lines() {
        let row = JobRow {
            id: Some("r1".to_owned()),
            role: Some("user".to_owned()),
            text: Some("hello".to_owned()),
            handoff_id: Some("t1".to_owned()),
            ..JobRow::default()
        };
        let encoded = encode_thread_jsonl(std::slice::from_ref(&row)).expect("encode");
        let mut with_blanks = b"\n".to_vec();
        with_blanks.extend_from_slice(&encoded);
        with_blanks.extend_from_slice(b"\n   \n");
        let parsed = parse_thread_jsonl("t1", &with_blanks).expect("parse");
        assert_eq!(parsed, vec![row]);
    }
}
