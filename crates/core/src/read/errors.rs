//! CORE-2, IT-2 (#375): the errors read model: the recorded fleet errors and the open IT tickets
//! of the stored snapshots, with a warning for the lines of the errors file that did not read and
//! for each snapshot file left out. It prints and refuses nothing.

use std::path::Path;

use serde_json::{json, Value};

use super::Warning;
use crate::fleet_errors::{self, FleetErrorRecord, Recorded};
use crate::it::{self, ItTicket};
use crate::CoreError;

#[derive(Debug)]
pub struct ErrorsAnswer {
    /// Newest first.
    pub fleet_errors: Vec<FleetErrorRecord>,
    /// The lines of the errors file that did not read.
    pub skipped_lines: usize,
    pub it_tickets: Vec<ItTicket>,
    /// The errors file first (`file` is its path), then the snapshot files.
    pub warnings: Vec<Warning>,
}

impl ErrorsAnswer {
    /// `{"fleet_errors": [..], "skipped_lines": n, "it_tickets": [..]}`.
    pub fn to_json(&self) -> Value {
        json!({
            "fleet_errors": self.fleet_errors,
            "skipped_lines": self.skipped_lines,
            "it_tickets": self.it_tickets,
        })
    }
}

/// The answer from the app data folder. No snapshot is no tickets. An errors file that exists and
/// does not read, or a snapshot folder that cannot be listed, is the error.
pub fn load(data: &Path) -> Result<ErrorsAnswer, CoreError> {
    let (recorded, mut warnings) = recorded(data)?;
    let (snaps, unread) = super::snapshots(data)?;
    warnings.extend(unread);
    Ok(ErrorsAnswer {
        fleet_errors: recorded.errors.iter().map(FleetErrorRecord::from).collect(),
        skipped_lines: recorded.skipped,
        it_tickets: it::open_tickets(&snaps),
        warnings,
    })
}

/// The recorded fleet errors alone, with one warning when lines of the errors file did not read.
/// For the window's banner when `load` fails on the snapshots.
pub fn recorded(data: &Path) -> Result<(Recorded, Vec<Warning>), CoreError> {
    let recorded = fleet_errors::load(data)?;
    let mut warnings = Vec::new();
    if recorded.skipped > 0 {
        warnings.push(Warning {
            file: fleet_errors::path(data).display().to_string(),
            reason: format!("{} line(s) did not read", recorded.skipped),
        });
    }
    Ok((recorded, warnings))
}
