//! FD-2, FD-11: the paid labeller calls of asks that ended with no chat thread, one JSON Lines
//! row each in `<data>/labelling-costs.jsonl`, in the job-log row shape (CORE-4); `frontdoor::ask`
//! writes it and Reports reads it; the fleet's ledger is never written.

use std::path::{Path, PathBuf};
use std::time::Duration;

use super::answer::LABELLER_ROLE;
use super::labeller::LabelSpent;
use crate::clock::UnixSeconds;
use crate::joblog::{JobRow, RowSource};
use crate::lock::FileLock;
use crate::{line_file, CoreError};

pub const LABEL_COSTS_FILE: &str = "labelling-costs.jsonl";
pub const LABEL_COSTS_LOCK_WAIT: Duration = Duration::from_secs(10);

pub fn path(data_dir: &Path) -> PathBuf {
    data_dir.join(LABEL_COSTS_FILE)
}

pub fn row(spent: &LabelSpent, now: UnixSeconds) -> JobRow {
    JobRow {
        id: Some(format!("labelling-{now}")),
        role: Some(LABELLER_ROLE.to_string()),
        lane: Some(spent.service.clone()),
        model: Some(spent.model.clone()),
        tokens_in: spent.tokens_in,
        tokens_out: spent.tokens_out,
        tokens: spent
            .tokens_in
            .zip(spent.tokens_out)
            .map(|(a, b)| a.saturating_add(b)),
        cost_usd: spent.cost_usd,
        source: RowSource::Chat,
        ..JobRow::default()
    }
}

pub fn record(data_dir: &Path, spent: &LabelSpent, now: UnixSeconds) -> Result<(), CoreError> {
    std::fs::create_dir_all(data_dir)
        .map_err(|e| CoreError::Io(format!("{}: {e}", data_dir.display())))?;
    let file = path(data_dir);
    let _lock = FileLock::take(&file, LABEL_COSTS_LOCK_WAIT)?;
    let line = serde_json::to_string(&row(spent, now))
        .map_err(|e| CoreError::Parse(format!("{}: {e}", file.display())))?;
    line_file::append(&file, &[line])
}

pub fn read(data_dir: &Path) -> Result<Vec<JobRow>, CoreError> {
    let file = path(data_dir);
    let lines = line_file::read(&file)?;
    lines
        .into_iter()
        .map(|(n, line)| {
            serde_json::from_str::<JobRow>(&line)
                .map_err(|e| CoreError::Parse(format!("{}: line {n}: {e}", file.display())))
        })
        .collect()
}
