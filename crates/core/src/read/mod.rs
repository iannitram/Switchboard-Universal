//! The read models: one core answer per view, for the window, the CLI and MCP alike. An answer
//! carries what it could not read as `Warning`s; how a face shows them is the face's own.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::github::poll;
use crate::github::snapshot::{SnapshotStore, Unreadable};
use crate::github::RepoSnapshot;
use crate::joblog;
use crate::CoreError;

pub mod budget;
pub mod constellation;
pub mod errors;
pub mod reports;
pub mod sky;
pub mod star;
pub mod waiting;

/// Something an answer leaves out: the file (or the chat thread), and why it did not read. For a
/// snapshot or ledger file `reason` names the file too, so the CLI prints `reason` alone.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Warning {
    pub file: String,
    pub reason: String,
}

impl From<&Unreadable> for Warning {
    fn from(bad: &Unreadable) -> Self {
        Warning {
            file: bad.path.display().to_string(),
            reason: bad.error.clone(),
        }
    }
}

/// What follows `<repo>: ` in the reason of a warning for a list a read cut short at its cap.
pub const CAP_START: &str = "the read stopped at ";

/// The end of that reason. A refresh does not bring back what a cap cut, so the CLI prints such a
/// reason with no other ending.
pub const CAP_ENDING: &str = "the rest is not shown";

/// Every stored snapshot in `data` that reads, sorted by repo name; a warning for every file
/// that does not (`SnapshotStore::load_each`), then one for each list a snapshot's `partial` names
/// that has a cap, in the snapshots' order (`is_cap_warning`).
pub fn snapshots(data: &Path) -> Result<(Vec<RepoSnapshot>, Vec<Warning>), CoreError> {
    let (snaps, bad) = SnapshotStore::new(data).load_each()?;
    let mut warnings: Vec<Warning> = bad.iter().map(Warning::from).collect();
    for snap in &snaps {
        for list in &snap.partial {
            let Some(cap) = poll::cap_of(list) else {
                continue;
            };
            let what = if list == "pulls" {
                "pull requests"
            } else {
                list.as_str()
            };
            warnings.push(Warning {
                file: snap.repo.clone(),
                reason: format!("{}: {CAP_START}{cap} {what}; {CAP_ENDING}", snap.repo),
            });
        }
    }
    Ok((snaps, warnings))
}

/// Whether `warning` says a read stopped at a cap (`snapshots`), not that a file did not read:
/// its `reason` is its `file` (the repo), `: `, `CAP_START`, and ends in `CAP_ENDING`. The reason
/// of a file that does not read begins with the kind of error, never with the file, so no error
/// text passes for one. `app/src/WarningLine.tsx` tells the two apart by the same rule.
pub fn is_cap_warning(warning: &Warning) -> bool {
    warning
        .reason
        .strip_prefix(warning.file.as_str())
        .and_then(|rest| rest.strip_prefix(": "))
        .is_some_and(|rest| rest.starts_with(CAP_START) && rest.ends_with(CAP_ENDING))
}

/// The warning for a ledger job id whose bare repo name matches two or more snapshots.
pub fn ambiguous_warning(id: &str) -> Warning {
    Warning {
        file: id.to_string(),
        reason: format!(
            "{id}: the ledger names this job's repo without an owner and two repos have that name; the job is marked on neither"
        ),
    }
}

/// The warning for the fleet ledger `files` that `joblog::read_ledger` failed on with `error`:
/// `reason` is the error's text, `file` the first file that fails when read alone (the first
/// listed, should none fail a second time).
pub(crate) fn ledger_warning(files: &[PathBuf], error: &CoreError) -> Warning {
    let bad = files
        .iter()
        .find(|file| joblog::read_ledger(std::slice::from_ref(*file)).is_err())
        .or(files.first());
    Warning {
        file: bad.map_or_else(String::new, |file| file.display().to_string()),
        reason: error.to_string(),
    }
}
