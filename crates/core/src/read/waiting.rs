//! WAIT-1, WAIT-3: the Waiting on you read model: the items of the stored snapshots, the local
//! items, the priority copy and the runner's open steps, with a warning for each snapshot file
//! left out. It prints and refuses nothing: a face decides what `nothing_read` means to it.

use std::path::Path;

use serde::Serialize;

use super::Warning;
use crate::clock::UnixSeconds;
use crate::waiting::{
    carry_seen, from_snapshots, handoff_expired, merge, oldest_age_minutes, priority_items,
    runner_items_at, Item, LocalItems,
};
use crate::CoreError;

/// Serializes as `{"items": [...], "warnings": [...], "ageMinutes": 12}`.
#[derive(Debug, Serialize)]
pub struct WaitingAnswer {
    /// Newest first.
    pub items: Vec<Item>,
    pub warnings: Vec<Warning>,
    /// GH-1: the age in whole minutes of the oldest snapshot read, `null` with none.
    #[serde(rename = "ageMinutes")]
    pub age_minutes: Option<i64>,
    /// No snapshot was read and there are no local or runner items. The priority copy's item does
    /// not count: it can be in `items` while this is true.
    #[serde(skip)]
    pub nothing_read: bool,
}

/// The answer from the app data folder at `now`. A local items file that does not read, or a
/// snapshot folder that cannot be listed, is the error. The snapshot's items keep the `since`
/// `seen.json` gives them (`carry_seen`); this read writes nothing.
pub fn load(data: &Path, now: UnixSeconds) -> Result<WaitingAnswer, CoreError> {
    let (snaps, warnings) = super::snapshots(data)?;
    let mut local = LocalItems::new(data).load()?;
    local.retain(|item| !handoff_expired(item, now));
    let runner = runner_items_at(data, now);
    let nothing_read = snaps.is_empty() && local.is_empty() && runner.is_empty();
    Ok(WaitingAnswer {
        items: merge(vec![
            carry_seen(data, from_snapshots(&snaps)),
            local,
            priority_items(data, now),
            runner,
        ]),
        warnings,
        age_minutes: oldest_age_minutes(&snaps, now),
        nothing_read,
    })
}
