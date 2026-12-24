//! The read models: one core answer per view, for the window, the CLI and MCP alike. An answer
//! carries what it could not read as `Warning`s; how a face shows them is the face's own.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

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

/// Every stored snapshot in `data` that reads, sorted by repo name, and a warning for every file
/// that does not (`SnapshotStore::load_each`).
pub fn snapshots(data: &Path) -> Result<(Vec<RepoSnapshot>, Vec<Warning>), CoreError> {
    let (snaps, bad) = SnapshotStore::new(data).load_each()?;
    Ok((snaps, bad.iter().map(Warning::from).collect()))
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
