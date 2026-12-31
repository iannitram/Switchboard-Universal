//! Harness-written handoff persisted after every builder turn (`docs/work-loop.md` §4 & §6 `handoff`).
//!
//! Built from objective facts (`files_changed`, `diff_stat`, check standings, fence violations,
//! failing tails, open unknowns) plus a bounded, explicitly labeled model closing note.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::{state_file, CoreError};

use super::judge::{tail_utf8, CheckValue, FenceViolation, RoundJudgment};

/// Maximum UTF-8 byte length retained from the model's closing reply.
pub const MAX_MODEL_CLOSING_BYTES: usize = 2_000;

/// Summary of line changes produced by a turn.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiffStat {
    pub files_changed: usize,
    pub insertions: usize,
    pub deletions: usize,
}

/// Standing summary for one check in a handoff record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckStanding {
    pub name: String,
    pub status: CheckValue,
    pub exit_code: i32,
    pub reason: String,
}

/// Inputs required to build a harness-written [`HandoffRecord`].
pub struct HandoffInput<'a> {
    pub star_id: &'a str,
    pub round: u32,
    pub lane: &'a str,
    pub model: &'a str,
    pub files_changed: &'a [String],
    pub diff_stat: DiffStat,
    pub judgment: &'a RoundJudgment,
    pub open_unknowns: &'a [String],
    pub model_closing_lines: &'a str,
}

/// Objective per-turn handoff stored on disk for the next fresh-context builder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HandoffRecord {
    pub star_id: String,
    pub round: u32,
    pub lane: String,
    pub model: String,
    pub files_changed: Vec<String>,
    pub diff_stat: DiffStat,
    pub check_standings: Vec<CheckStanding>,
    pub fence_violations: Vec<FenceViolation>,
    pub failing_tails: Vec<(String, String)>,
    pub open_unknowns: Vec<String>,
    /// Bounded, model-reported closing lines (never trusted alone).
    pub model_closing_note: String,
}

/// Build a [`HandoffRecord`] from objective round facts and a bounded model closing note.
pub fn build_handoff(input: HandoffInput<'_>) -> HandoffRecord {
    let check_standings = input
        .judgment
        .checks
        .iter()
        .map(|c| CheckStanding {
            name: c.name.clone(),
            status: c.status,
            exit_code: c.exit_code,
            reason: c.reason.clone(),
        })
        .collect();

    let failing_tails = input
        .judgment
        .checks
        .iter()
        .filter(|c| c.status != CheckValue::Good && !c.output_tail.is_empty())
        .map(|c| (c.name.clone(), c.output_tail.clone()))
        .collect();

    let model_closing_note = tail_utf8(input.model_closing_lines.trim(), MAX_MODEL_CLOSING_BYTES);

    HandoffRecord {
        star_id: input.star_id.to_string(),
        round: input.round,
        lane: input.lane.to_string(),
        model: input.model.to_string(),
        files_changed: input.files_changed.to_vec(),
        diff_stat: input.diff_stat,
        check_standings,
        fence_violations: input.judgment.fence_violations.clone(),
        failing_tails,
        open_unknowns: input.open_unknowns.to_vec(),
        model_closing_note,
    }
}

impl HandoffRecord {
    /// Render a deterministic text summary suitable for Section 4 of the catch-up packet.
    pub fn render(&self) -> String {
        let mut lines = Vec::new();
        lines.push(format!(
            "Star: {} | Round: {} | Builder: {} ({})",
            self.star_id, self.round, self.lane, self.model
        ));
        lines.push(format!(
            "Diff stat: {} files changed (+{} / -{})",
            self.diff_stat.files_changed, self.diff_stat.insertions, self.diff_stat.deletions
        ));
        if !self.files_changed.is_empty() {
            lines.push(format!("Files: {}", self.files_changed.join(", ")));
        }
        if !self.check_standings.is_empty() {
            lines.push("Checks:".to_string());
            for c in &self.check_standings {
                lines.push(format!(
                    "- {}: {} (exit {}) - {}",
                    c.name,
                    c.status.as_str(),
                    c.exit_code,
                    c.reason
                ));
            }
        }
        if !self.fence_violations.is_empty() {
            lines.push("Fence violations:".to_string());
            for v in &self.fence_violations {
                lines.push(format!("- {}: {}", v.path, v.reason));
            }
        }
        if !self.open_unknowns.is_empty() {
            lines.push("Open unknowns:".to_string());
            for u in &self.open_unknowns {
                lines.push(format!("- {u}"));
            }
        }
        if !self.model_closing_note.is_empty() {
            lines.push(format!(
                "Model-reported closing note (unverified): {}",
                self.model_closing_note
            ));
        }
        lines.join("\n")
    }
}

fn handoff_filename(star_id: &str) -> String {
    let safe: String = star_id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    format!("{safe}.handoff.json")
}

/// Disk store for per-star handoff records using atomic `crate::state_file` writes.
pub struct HandoffStore {
    dir: PathBuf,
}

impl HandoffStore {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    pub fn path_for(&self, star_id: &str) -> PathBuf {
        self.dir.join(handoff_filename(star_id))
    }

    pub fn save(&self, record: &HandoffRecord) -> Result<(), CoreError> {
        state_file::save(&self.path_for(&record.star_id), record)
    }

    pub fn load(&self, star_id: &str) -> Result<Option<HandoffRecord>, CoreError> {
        #[derive(Default)]
        struct Saved(Option<HandoffRecord>);
        impl<'de> serde::Deserialize<'de> for Saved {
            fn deserialize<D: serde::Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
                HandoffRecord::deserialize(from).map(|r| Saved(Some(r)))
            }
        }
        state_file::load::<Saved>(&self.path_for(star_id)).map(|s| s.0)
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }
}
