//! MCP-1: the Constellation read model: one repo's constellation from the sky model, with the
//! warnings `read::sky::load` gives. It prints and refuses nothing: a face decides what
//! `no_snapshot` and a repo that is not there mean to it.

use std::path::{Path, PathBuf};

use super::Warning;
use crate::clock::UnixSeconds;
use crate::guarded;
use crate::sky::model::Constellation;
use crate::CoreError;

/// One repo's answer. `constellation` is `None` when the repo is not in the model, or when there
/// is no model at all (`no_snapshot`).
#[derive(Debug)]
pub struct ConstellationAnswer {
    pub constellation: Option<Constellation>,
    /// No snapshot was read, so there is no sky model.
    pub no_snapshot: bool,
    /// What `read::sky::load` left out.
    pub warnings: Vec<Warning>,
}

/// The answer for `repo` (`owner/name` or the bare name) from the app data folder at `now`.
/// `ledger` is what `joblog::ledger_files` found, or `None` without a pipeline checkout. A bare
/// name that two owners share is the error (`guarded::resolve_repo`), as is what `sky` fails on.
pub fn load(
    data: &Path,
    ledger: Option<&[PathBuf]>,
    now: UnixSeconds,
    repo: &str,
) -> Result<ConstellationAnswer, CoreError> {
    let sky = super::sky::load(data, ledger, now)?;
    let Some(model) = sky.model else {
        return Ok(ConstellationAnswer {
            constellation: None,
            no_snapshot: true,
            warnings: sky.warnings,
        });
    };
    let full = guarded::resolve_repo(repo, model.constellations.iter().map(|c| c.repo.as_str()))?;
    let constellation = full
        .and_then(|full| model.constellations.iter().find(|c| c.repo == full))
        .cloned();
    Ok(ConstellationAnswer {
        constellation,
        no_snapshot: false,
        warnings: sky.warnings,
    })
}
