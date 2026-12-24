//! SKY-1 to SKY-9: the Sky read model: the `SkyModel` the window paints, the rows `sky` prints,
//! and a warning for each snapshot file left out and for a fleet ledger that does not read, in
//! which case no job is in flight. It prints and refuses nothing. Finding the ledger files is the
//! face's own: the faces follow different rules for the fleet state folder.

use std::path::{Path, PathBuf};

use super::Warning;
use crate::clock::UnixSeconds;
use crate::joblog;
use crate::sky::model::{self, SkyModel};
use crate::CoreError;

/// One constellation as `sky` prints it.
#[derive(Debug, Clone, PartialEq)]
pub struct SkyRow {
    pub repo: String,
    pub brightness: f64,
    pub open: usize,
    pub drifted: usize,
    /// The priority copy's age in days, the same on every row (SKY-9).
    pub priority_age_days: Option<i64>,
}

#[derive(Debug)]
pub struct SkyAnswer {
    /// `None` exactly when no snapshot was read.
    pub model: Option<SkyModel>,
    /// One per constellation, in placement order; empty when there is no model.
    pub rows: Vec<SkyRow>,
    /// The snapshot files first, then the ledger.
    pub warnings: Vec<Warning>,
}

/// The answer from the app data folder at `now`. `ledger` is what `joblog::ledger_files` found,
/// or `None` without a pipeline checkout. A snapshot folder that cannot be listed, a priority
/// copy that does not read or a bad ROADMAP.md is the error.
pub fn load(
    data: &Path,
    ledger: Option<&[PathBuf]>,
    now: UnixSeconds,
) -> Result<SkyAnswer, CoreError> {
    let (snaps, mut warnings) = super::snapshots(data)?;
    let files = ledger.unwrap_or_default();
    let events = joblog::read_ledger(files).unwrap_or_else(|e| {
        warnings.push(ledger_warning(files, &e));
        Vec::new()
    });
    if snaps.is_empty() {
        return Ok(SkyAnswer {
            model: None,
            rows: Vec::new(),
            warnings,
        });
    }
    let model = model::build_from(data, &snaps, &events, now)?;
    let rows = model
        .constellations
        .iter()
        .map(|c| SkyRow {
            repo: c.repo.clone(),
            brightness: c.brightness,
            open: snaps
                .iter()
                .find(|s| s.repo == c.repo)
                .map_or(0, |s| s.issues.iter().filter(|i| i.state == "open").count()),
            drifted: c.drift.len(),
            priority_age_days: model.priority_age_days,
        })
        .collect();
    Ok(SkyAnswer {
        model: Some(model),
        rows,
        warnings,
    })
}

/// The warning for `files` that `read_ledger` failed on with `error`: it names the first file
/// that fails when read alone (the first listed, should none fail a second time).
fn ledger_warning(files: &[PathBuf], error: &CoreError) -> Warning {
    let bad = files
        .iter()
        .find(|file| joblog::read_ledger(std::slice::from_ref(*file)).is_err())
        .or(files.first());
    Warning {
        file: bad.map_or_else(String::new, |file| file.display().to_string()),
        reason: error.to_string(),
    }
}
