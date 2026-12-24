//! REP-1, REP-3: the Reports read model: the reports from the done cards, the job log and the
//! chat threads, with each chat thread left out because it did not read. A done card that does not
//! read is not among them: `reports::read_done_cards` names it on stderr. Finding the pipeline
//! checkout and reading `FLEET_STATE_DIR` is the face's own.

use std::ffi::OsStr;
use std::path::Path;

use super::Warning;
use crate::fleet::FleetBridge;
use crate::reports::{self, Filter, Report, ThreadWarning};
use crate::CoreError;

#[derive(Debug)]
pub struct ReportsRead {
    /// Newest first.
    pub reports: Vec<Report>,
    /// The chat threads left out, as the window's answer carries them.
    pub threads: Vec<ThreadWarning>,
}

impl ReportsRead {
    /// Each left-out thread as a `Warning`: `file` is `chat thread <id>`, or `chat thread store`
    /// when the store itself did not list.
    pub fn warnings(&self) -> Vec<Warning> {
        self.threads
            .iter()
            .map(|thread| Warning {
                file: match &thread.thread_id {
                    Some(id) => format!("chat thread {id}"),
                    None => "chat thread store".to_string(),
                },
                reason: thread.reason.clone(),
            })
            .collect()
    }
}

/// The reports for the pipeline checkout of `fleet`, narrowed by `filter`. `state` is the
/// `FLEET_STATE_DIR` value; `data` is the app data folder, which holds the chat threads (none
/// without it). A done-card folder or a job log that does not read is the error.
pub fn load(
    fleet: &FleetBridge,
    state: Option<&OsStr>,
    data: Option<&Path>,
    filter: Option<&Filter>,
) -> Result<ReportsRead, CoreError> {
    let (rows, threads) = data.map(reports::thread_rows_checked).unwrap_or_default();
    Ok(ReportsRead {
        reports: reports::load(fleet, state, &rows, filter)?,
        threads,
    })
}
