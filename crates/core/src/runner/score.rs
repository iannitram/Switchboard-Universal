//! `run-scoring` (#412): sample finished runs at each scorer's `sample_rate`, return one
//! `ScoreRow` per `(sampled_run, scorer)`, persist rating events atomically to
//! `<state>/ledger/ratings.jsonl` (`ScoreStore`, deduplicating already-scored `(unit, scorer)`
//! pairs across runs), batch failed ratings into one proposed spec diff opened as a PR (never
//! editing a spec on `main` directly), and raise one `WaitingItem` in `RunnerItems` for the owner
//! (`owner-merges-spec-diff`).

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::spec::{Scorer, Spec};
use super::state::RunState;
use super::waiting::{RunnerItems, WaitingItem};
use crate::clock::UnixSeconds;
use crate::lock::FileLock;
use crate::waiting::LOCAL_LOCK_WAIT;
use crate::CoreError;

const SCORE_LOCK_HOLDER: &str = "runner score ledger";

/// One rating row written for a sampled finished run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScoreRow {
    pub unit: String,
    pub spec: String,
    pub scorer: String,
    pub label: String,
    pub score: f64,
    pub passed: bool,
}

/// Grades one run against one scorer.
pub trait Grader {
    fn grade(
        &self,
        spec: &Spec,
        run: &RunState,
        scorer: &Scorer,
    ) -> Result<(String, f64), CoreError>;
}

/// Opens a pull request for a batched spec diff (never editing `main` directly).
pub trait SpecProposer {
    /// Open one PR proposing changes for `failed` ratings; returns the PR number.
    fn open_spec_pr(&self, spec: &Spec, failed: &[ScoreRow]) -> Result<u64, CoreError>;
}

/// Outcome of running `score_sample` or `score_sample_into_store`.
#[derive(Debug, Clone, PartialEq)]
pub struct SampleReport {
    pub rows: Vec<ScoreRow>,
    pub failed: Vec<ScoreRow>,
    pub pr: Option<u64>,
    pub waiting: Option<WaitingItem>,
}

/// Persistent JSONL ledger store (`<state_dir>/ledger/ratings.jsonl`) for `ScoreRow` ratings.
#[derive(Debug, Clone)]
pub struct ScoreStore {
    path: PathBuf,
}

impl ScoreStore {
    pub fn new(state_dir: &Path) -> Self {
        Self {
            path: state_dir.join("ledger").join("ratings.jsonl"),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Read every stored `ScoreRow` from `ratings.jsonl` in append order.
    pub fn read_all(&self) -> Result<Vec<ScoreRow>, CoreError> {
        let lines = crate::line_file::read(&self.path)?;
        let mut rows = Vec::new();
        for (line_no, text) in lines {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                continue;
            }
            let val: Value = serde_json::from_str(trimmed)
                .map_err(|e| CoreError::Parse(format!("{}:{line_no}: {e}", self.path.display())))?;
            let Some(obj) = val.as_object() else {
                return Err(CoreError::Parse(format!(
                    "{}:{line_no}: expected JSON object",
                    self.path.display()
                )));
            };
            if let Some(ev) = obj.get("event").and_then(Value::as_str) {
                if ev != "rating" {
                    continue;
                }
            }
            let Some(scorer) = obj.get("scorer").and_then(Value::as_str) else {
                continue;
            };
            let Some(unit) = obj
                .get("unit")
                .or_else(|| obj.get("id"))
                .and_then(Value::as_str)
            else {
                continue;
            };
            let spec = obj
                .get("spec")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            let label = obj
                .get("label")
                .or_else(|| obj.get("rating"))
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            let score = obj
                .get("score_num")
                .and_then(Value::as_f64)
                .or_else(|| obj.get("score").and_then(Value::as_f64))
                .or_else(|| {
                    obj.get("score")
                        .and_then(Value::as_str)
                        .and_then(|s| s.parse::<f64>().ok())
                })
                .ok_or_else(|| {
                    CoreError::Parse(format!(
                        "{}:{line_no}: missing numeric score",
                        self.path.display()
                    ))
                })?;
            let passed = obj.get("passed").and_then(Value::as_bool).unwrap_or(false);
            rows.push(ScoreRow {
                unit: unit.to_string(),
                spec,
                scorer: scorer.to_string(),
                label,
                score,
                passed,
            });
        }
        Ok(rows)
    }

    /// Append `rows` as `event: "rating"` JSONL entries under `FileLock`.
    pub fn append_rows(&self, rows: &[ScoreRow], now: UnixSeconds) -> Result<usize, CoreError> {
        if rows.is_empty() {
            return Ok(0);
        }
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| CoreError::Io(format!("{}: {e}", parent.display())))?;
        }
        let _guard = FileLock::take_for(&self.path, LOCAL_LOCK_WAIT, SCORE_LOCK_HOLDER)?;
        let lines: Vec<String> = rows
            .iter()
            .map(|row| {
                json!({
                    "event": "rating",
                    "id": row.unit,
                    "unit": row.unit,
                    "spec": row.spec,
                    "scorer": row.scorer,
                    "label": row.label,
                    "rating": row.label,
                    "score": format!("{:.4}", row.score),
                    "score_num": row.score,
                    "passed": row.passed,
                    "ts": now,
                })
                .to_string()
            })
            .collect();
        crate::line_file::append(&self.path, &lines)?;
        Ok(rows.len())
    }
}

/// Deterministic unit-hash fraction in `[0.0, 1.0)` for sampling.
pub fn sample_bucket(unit: &str, scorer_id: &str) -> f64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in unit.bytes().chain([0xff]).chain(scorer_id.bytes()) {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    (hash as f64) / ((u64::MAX as f64) + 1.0)
}

/// Whether `run` is selected for `scorer` at `scorer.sample_rate`.
pub fn should_sample(run: &RunState, scorer: &Scorer) -> bool {
    if scorer.sample_rate <= 0.0 {
        return false;
    }
    if scorer.sample_rate >= 1.0 {
        return true;
    }
    sample_bucket(&run.unit, &scorer.id) < scorer.sample_rate
}

/// Grade the sampled subset of finished `runs` against each scorer in `spec`, batch failed
/// ratings into one PR via `proposer`, and raise one `WaitingItem` in `waiting` for the
/// `owner-merges-spec-diff` step.
pub fn score_sample(
    spec: &Spec,
    runs: &[RunState],
    grader: &dyn Grader,
    proposer: &dyn SpecProposer,
    waiting: &RunnerItems,
    now: UnixSeconds,
) -> Result<SampleReport, CoreError> {
    score_selected(spec, runs, None, grader, proposer, waiting, None, now)
}

/// Grade sampled finished `runs`, skipping `(unit, scorer)` pairs already recorded in `store`
/// unless `rescore` is true, and append newly graded `ScoreRow`s to `store`.
#[allow(clippy::too_many_arguments)]
pub fn score_sample_into_store(
    spec: &Spec,
    runs: &[RunState],
    grader: &dyn Grader,
    proposer: &dyn SpecProposer,
    waiting: &RunnerItems,
    store: &ScoreStore,
    rescore: bool,
    now: UnixSeconds,
) -> Result<SampleReport, CoreError> {
    let already = if rescore {
        None
    } else {
        let existing = store.read_all()?;
        let set: HashSet<(String, String)> = existing
            .into_iter()
            .filter(|r| r.spec == spec.id)
            .map(|r| (r.unit, r.scorer))
            .collect();
        Some(set)
    };
    score_selected(
        spec,
        runs,
        already.as_ref(),
        grader,
        proposer,
        waiting,
        Some(store),
        now,
    )
}

#[allow(clippy::too_many_arguments)]
fn score_selected(
    spec: &Spec,
    runs: &[RunState],
    skip: Option<&HashSet<(String, String)>>,
    grader: &dyn Grader,
    proposer: &dyn SpecProposer,
    waiting: &RunnerItems,
    store: Option<&ScoreStore>,
    now: UnixSeconds,
) -> Result<SampleReport, CoreError> {
    let mut rows = Vec::new();
    let mut failed = Vec::new();

    for run in runs {
        let terminal = spec.states.iter().any(|s| s.id == run.state && s.terminal);
        if !terminal {
            continue;
        }
        for scorer in &spec.scorers {
            if !should_sample(run, scorer) {
                continue;
            }
            if skip.is_some_and(|s| s.contains(&(run.unit.clone(), scorer.id.clone()))) {
                continue;
            }
            let (label, score) = grader.grade(spec, run, scorer)?;
            let passed = score >= scorer.pass_threshold;
            let row = ScoreRow {
                unit: run.unit.clone(),
                spec: spec.id.clone(),
                scorer: scorer.id.clone(),
                label,
                score,
                passed,
            };
            if !passed {
                failed.push(row.clone());
            }
            rows.push(row);
        }
    }

    if let Some(store) = store {
        store.append_rows(&rows, now)?;
    }

    if failed.is_empty() {
        return Ok(SampleReport {
            rows,
            failed,
            pr: None,
            waiting: None,
        });
    }

    let pr = proposer.open_spec_pr(spec, &failed)?;
    let step = spec
        .steps
        .iter()
        .find(|s| s.id == "owner-merges-spec-diff")
        .ok_or_else(|| {
            CoreError::Parse(format!("spec {}: missing owner-merges-spec-diff", spec.id))
        })?;
    let ask = step.ask.as_ref().ok_or_else(|| {
        CoreError::Parse(format!(
            "spec {}: owner-merges-spec-diff has no ask",
            spec.id
        ))
    })?;
    let item = waiting.raise(spec, step, &format!("pr#{pr}"), ask, now)?;

    Ok(SampleReport {
        rows,
        failed,
        pr: Some(pr),
        waiting: Some(item),
    })
}
