//! Pure-Rust CalDAV-to-Waiting item synchronizer, first-seen carrier, and
//! completion dispatcher with zero stored credentials (`WAIT-1`, `WAIT-2`,
//! `WAIT-3`, `U7`, `R34`).

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::clock::UnixSeconds;
use crate::lock::FileLock;
use crate::state_file;
use crate::waiting::{self, CalDav, Item, Source, SEEN_LOCK_WAIT};
use crate::CoreError;

const CALDAV_LINK_PREFIX: &str = "caldav:";
const CALDAV_SEEN_REL_PATH: &str = "waiting/caldav_seen.json";
const LOCK_HOLDER: &str = "caldav first-seen carrier";

/// Summary of a CalDAV-to-Waiting synchronization pass.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CalDavSyncReport {
    pub items: Vec<Item>,
    pub newly_seen: usize,
    pub carried_seen: usize,
    pub dropped_completed: usize,
}

/// Validates a bare CalDAV UID or `"caldav:<uid>"` link and returns the bare UID.
pub fn validate_caldav_uid(uid_or_link: &str) -> Result<String, CoreError> {
    let uid = uid_or_link
        .strip_prefix(CALDAV_LINK_PREFIX)
        .unwrap_or(uid_or_link);

    if uid.trim().is_empty() {
        return Err(CoreError::Refused(
            "CalDAV UID must not be empty or whitespace".to_string(),
        ));
    }
    if uid != uid.trim() {
        return Err(CoreError::Refused(format!(
            "CalDAV UID `{uid}` must not have leading or trailing whitespace"
        )));
    }
    if uid.chars().any(char::is_control) {
        return Err(CoreError::Refused(
            "CalDAV UID must not contain control characters".to_string(),
        ));
    }
    if uid == "."
        || uid.starts_with(CALDAV_LINK_PREFIX)
        || uid.contains('/')
        || uid.contains('\\')
        || uid.contains("..")
    {
        return Err(CoreError::Refused(format!(
            "CalDAV UID `{uid}` must not contain path separators or traversal sequences"
        )));
    }

    Ok(uid.to_string())
}

fn validate_now(now: UnixSeconds) -> Result<(), CoreError> {
    if now < 0 {
        return Err(CoreError::Refused(format!(
            "timestamp must be non-negative, got {now}"
        )));
    }
    Ok(())
}

fn sort_items(items: &mut [Item]) {
    items.sort_by(|a, b| b.since.cmp(&a.since).then_with(|| a.link.cmp(&b.link)));
}

fn item_matches(a: &Item, b: &Item) -> bool {
    a.source == b.source && a.link == b.link
}

fn validate_items(items: &[Item]) -> Result<(), CoreError> {
    let mut seen_uids = BTreeSet::new();
    for item in items {
        if let Source::CalDavTask { uid } = &item.source {
            let clean = validate_caldav_uid(uid)?;
            if !seen_uids.insert(clean.clone()) {
                return Err(CoreError::Refused(format!(
                    "duplicate CalDAV task UID `{clean}`"
                )));
            }
        }
    }
    Ok(())
}

pub fn sync_caldav_items(
    caldav: &dyn CalDav,
    data_dir: Option<&Path>,
    now: UnixSeconds,
) -> Result<CalDavSyncReport, CoreError> {
    validate_now(now)?;

    let mut current = waiting::from_caldav(caldav, now)?;
    validate_items(&current)?;

    let Some(dir) = data_dir else {
        sort_items(&mut current);
        let newly_seen = current.len();
        return Ok(CalDavSyncReport {
            items: current,
            newly_seen,
            carried_seen: 0,
            dropped_completed: 0,
        });
    };

    let path = dir.join(CALDAV_SEEN_REL_PATH);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|err| CoreError::Io(format!("create {}: {err}", parent.display())))?;
    }

    let _lock = FileLock::take_for(&path, SEEN_LOCK_WAIT, LOCK_HOLDER)?;

    let previous: Vec<Item> = if path.exists() {
        state_file::load(&path)?
    } else {
        Vec::new()
    };

    let carried_seen = current
        .iter()
        .filter(|item| previous.iter().any(|prev| item_matches(item, prev)))
        .count();
    let newly_seen = current.len().saturating_sub(carried_seen);
    let dropped_completed = previous
        .iter()
        .filter(|prev| !current.iter().any(|item| item_matches(item, prev)))
        .count();

    let mut carried = waiting::carry(&previous, current);
    sort_items(&mut carried);

    if carried != previous {
        state_file::save(&path, &carried)?;
    }

    Ok(CalDavSyncReport {
        items: carried,
        newly_seen,
        carried_seen,
        dropped_completed,
    })
}

pub fn load_waiting_with_caldav(
    data_dir: &Path,
    caldav: &dyn CalDav,
    now: UnixSeconds,
) -> Result<Vec<Item>, CoreError> {
    validate_now(now)?;

    let mut items = waiting::load_at(data_dir, now)?;
    let report = sync_caldav_items(caldav, Some(data_dir), now)?;
    items.extend(report.items);
    sort_items(&mut items);
    Ok(items)
}

pub fn complete_caldav_waiting_item(
    caldav: &dyn CalDav,
    data_dir: Option<&Path>,
    uid_or_link: &str,
    now: UnixSeconds,
) -> Result<Source, CoreError> {
    validate_now(now)?;
    let uid = validate_caldav_uid(uid_or_link)?;

    let open = waiting::from_caldav(caldav, now)?;
    let item = open
        .into_iter()
        .find(
            |item| matches!(&item.source, Source::CalDavTask { uid: open_uid } if open_uid == &uid),
        )
        .ok_or_else(|| CoreError::Refused(format!("CalDAV task `{uid}` is not open")))?;

    let completed = waiting::tick_caldav(caldav, &item)?;

    if let Some(dir) = data_dir {
        sync_caldav_items(caldav, Some(dir), now)?;
    }

    Ok(completed)
}
