//! The read models: one core answer per view, for the window, the CLI and MCP alike. An answer
//! carries what it could not read as `Warning`s; how a face shows them is the face's own.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::github::snapshot::{SnapshotStore, Unreadable};
use crate::github::RepoSnapshot;
use crate::CoreError;

pub mod constellation;
pub mod sky;
pub mod star;
pub mod waiting;

/// Something an answer leaves out: the file, and why it did not read (`reason` names the file).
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
