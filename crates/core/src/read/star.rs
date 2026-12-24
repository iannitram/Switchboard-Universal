//! SKY-8, MCP-1: the Star read model: the facts of one issue from the stored snapshots (its size,
//! the PR that closes it) and the fleet job in flight on it, with a warning for each snapshot
//! file left out and for a fleet ledger that does not read, in which case the job is not read.
//! It prints and refuses nothing. Finding the ledger files is the face's own.

use std::path::{Path, PathBuf};

use super::Warning;
use crate::github::merge::review_text;
use crate::guarded;
use crate::joblog;
use crate::sky::jobs;
use crate::CoreError;

/// The PR that closes a star.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StarFactsPr {
    pub number: u64,
    pub state: String,
    /// The last R25 verdict, `PASS` or `FAIL`, marked when not on the head (`review_text`).
    pub review: Option<String>,
    /// The combined check state on the head.
    pub ci: String,
}

/// One issue's facts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StarFacts {
    pub repo: String,
    pub number: u64,
    pub title: String,
    pub state: String,
    pub labels: Vec<String>,
    pub size: Option<String>,
    pub pr: Option<StarFactsPr>,
    /// The fleet job running on it; `None` inside `Some` when the job log holds none, and the
    /// outer `None` when the job log was not read (no ledger files given, or one did not read).
    pub job: Option<Option<String>>,
}

/// `star` is `None` when the repo or the issue is not there, or when no snapshot was read
/// (`no_snapshot`).
#[derive(Debug)]
pub struct StarAnswer {
    pub star: Option<StarFacts>,
    pub no_snapshot: bool,
    /// The snapshot files first, then the ledger.
    pub warnings: Vec<Warning>,
}

/// The answer for issue `number` of `repo` (`owner/name` or the bare name) from the app data
/// folder. `ledger` is what `joblog::ledger_files` found, or `None` without a pipeline checkout;
/// it is read only when the issue is there. A snapshot folder that cannot be listed is the
/// error, as is a bare name that two owners share (`guarded::resolve_repo`).
pub fn load(
    data: &Path,
    ledger: Option<&[PathBuf]>,
    repo: &str,
    number: u64,
) -> Result<StarAnswer, CoreError> {
    let (snaps, mut warnings) = super::snapshots(data)?;
    if snaps.is_empty() {
        return Ok(StarAnswer {
            star: None,
            no_snapshot: true,
            warnings,
        });
    }
    let full = guarded::resolve_repo(repo, snaps.iter().map(|s| s.repo.as_str()))?;
    let snap = full.and_then(|full| snaps.iter().find(|s| s.repo == full));
    let Some((snap, issue)) =
        snap.and_then(|s| Some((s, s.issues.iter().find(|i| i.number == number)?)))
    else {
        return Ok(StarAnswer {
            star: None,
            no_snapshot: false,
            warnings,
        });
    };
    let job = ledger.and_then(|files| match joblog::read_ledger(files) {
        Ok(events) => {
            // Every snapshot's repo, as the Sky passes, so a bare name resolves alike.
            let repos: Vec<String> = snaps.iter().map(|s| s.repo.clone()).collect();
            Some(
                jobs::in_flight(&events, &repos)
                    .into_iter()
                    .find(|job| job.repo == snap.repo && job.number == number)
                    .map(|job| job.job),
            )
        }
        Err(e) => {
            warnings.push(ledger_warning(files, &e));
            None
        }
    });
    let star = StarFacts {
        repo: snap.repo.clone(),
        number,
        title: issue.title.clone(),
        state: issue.state.clone(),
        labels: issue.labels.clone(),
        size: issue
            .labels
            .iter()
            .find_map(|label| label.strip_prefix("size:"))
            .map(str::to_string),
        pr: snap
            .pulls
            .iter()
            .find(|pr| pr.closes.contains(&number))
            .map(|pr| StarFactsPr {
                number: pr.number,
                state: pr.state.clone(),
                review: review_text(pr),
                ci: pr.ci_on_head.clone(),
            }),
        job,
    };
    Ok(StarAnswer {
        star: Some(star),
        no_snapshot: false,
        warnings,
    })
}

/// The warning for `files` that `read_ledger` failed on with `error`, by the Sky read's rule: it
/// names the first file that fails when read alone (the first listed, should none fail a second
/// time).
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
