//! REP-1, REP-3: the Reports read model: the reports from the done cards, the job log, the chat
//! threads and the threadless labelling costs (`frontdoor::label_costs`), with each chat thread
//! or labelling costs file left out because it did not read. A done card that does not read is
//! not among them: `reports::read_done_cards` names it on stderr. Finding the pipeline checkout
//! and reading `FLEET_STATE_DIR` is the face's own.

use std::ffi::OsStr;
use std::path::Path;

use super::Warning;
use crate::fleet::FleetBridge;
use crate::frontdoor::label_costs;
use crate::reports::{self, Filter, Report, ThreadWarning};
use crate::CoreError;

#[derive(Debug)]
pub struct ReportsRead {
    /// Newest first, with the threadless labelling report last when present.
    pub reports: Vec<Report>,
    /// The chat threads left out, as the window's answer carries them.
    pub threads: Vec<ThreadWarning>,
    /// Why the labelling costs were left out, when `labelling-costs.jsonl` did not read.
    pub labelling: Option<String>,
}

impl ReportsRead {
    /// Each left-out thread as a `Warning`: `file` is `chat thread <id>`, or `chat thread store`
    /// when the store itself did not list, then `labelling costs` when that file did not read.
    pub fn warnings(&self) -> Vec<Warning> {
        let mut warnings: Vec<Warning> = self
            .threads
            .iter()
            .map(|thread| Warning {
                file: match &thread.thread_id {
                    Some(id) => format!("chat thread {id}"),
                    None => "chat thread store".to_string(),
                },
                reason: thread.reason.clone(),
            })
            .collect();
        if let Some(reason) = &self.labelling {
            warnings.push(Warning {
                file: "labelling costs".to_string(),
                reason: reason.clone(),
            });
        }
        warnings
    }
}

pub fn load(
    fleet: &FleetBridge,
    state: Option<&OsStr>,
    data: Option<&Path>,
    filter: Option<&Filter>,
) -> Result<ReportsRead, CoreError> {
    let (rows, threads) = data.map(reports::thread_rows_checked).unwrap_or_default();
    let mut reports = reports::load(fleet, state, &rows, filter)?;
    let mut labelling = None;
    if let Some(data) = data {
        match label_costs::read(data) {
            Ok(cost_rows) => {
                if let Some(report) = reports::from_labelling(&cost_rows) {
                    let kept = match filter {
                        Some(f) => !reports::filter(std::slice::from_ref(&report), f).is_empty(),
                        None => true,
                    };
                    if kept {
                        reports.push(report);
                    }
                }
            }
            Err(e) => labelling = Some(e.to_string()),
        }
    }
    Ok(ReportsRead {
        reports,
        threads,
        labelling,
    })
}
