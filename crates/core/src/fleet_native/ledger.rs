//! Native Rust ledger and done-card writer (`fleet-rust`).
//!
//! Writes per-machine JSONL lifecycle events (`start`/`end`) under file locks
//! and persists per-job done cards atomically under `jobs/done/<safe_id>.json`.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::abilities::canon_machine;
use crate::clock::UnixSeconds;
use crate::fleet_native::pick::NativeFailureClass;
use crate::joblog::{row_from_ledger, JobRow};
use crate::lock::FileLock;
use crate::CoreError;
use crate::{line_file, state_file};

const LOCK_WAIT: Duration = Duration::from_secs(5);

/// Outcome record for a single verification check attached to a done card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NativeCheckRecord {
    pub name: String,
    pub status: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// Complete done-card payload emitted by a native worker on job completion.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NativeDoneCard {
    pub id: String,
    pub repo: String,
    pub title: String,
    pub kind: String,
    pub lane: String,
    pub model: String,
    pub outcome: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure_mode: Option<String>,
    pub failure_class: NativeFailureClass,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pr_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub files_changed: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loc_changed: Option<u64>,
    #[serde(default)]
    pub checks: Vec<NativeCheckRecord>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tokens_in: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tokens_out: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost_usd: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seconds: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attempt: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rounds: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rating: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub handoff_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub escalation_step: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review_fix_loc: Option<u64>,
    pub finished_at: UnixSeconds,
}

/// File-backed ledger and done-card store for a single fleet machine.
#[derive(Debug, Clone)]
pub struct NativeLedgerStore {
    state_dir: PathBuf,
    machine: String,
}

fn validate_non_empty(value: &str, field: &str) -> Result<(), CoreError> {
    if value.trim().is_empty() || value.chars().any(char::is_control) {
        return Err(CoreError::Refused(format!(
            "invalid {field}: must be non-empty without control characters"
        )));
    }
    Ok(())
}

fn validate_repo(repo: &str) -> Result<(), CoreError> {
    if repo != repo.trim() {
        return Err(CoreError::Refused(format!(
            "invalid repo '{repo}'; leading or trailing whitespace is not allowed"
        )));
    }
    let mut parts = repo.split('/');
    let owner = parts.next().unwrap_or("");
    let name = parts.next().unwrap_or("");
    let bad_seg = |s: &str| s.is_empty() || s == "." || s == "..";
    if bad_seg(owner)
        || bad_seg(name)
        || parts.next().is_some()
        || repo.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return Err(CoreError::Refused(format!(
            "invalid repo '{repo}'; expected owner/name"
        )));
    }
    Ok(())
}

fn validate_non_negative_finite(value: Option<f64>, field: &str) -> Result<(), CoreError> {
    if let Some(v) = value {
        if !v.is_finite() || v < 0.0 {
            return Err(CoreError::Refused(format!(
                "invalid {field}: must be finite and >= 0.0, got {v}"
            )));
        }
    }
    Ok(())
}

fn normalize_check_status(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "pass" | "passed" | "ok" => "passed".to_string(),
        "fail" | "failed" | "error" => "failed".to_string(),
        "warn" | "warning" => "warn".to_string(),
        _ => raw.trim().to_string(),
    }
}

fn format_rfc3339_utc(secs: UnixSeconds) -> String {
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let hour = rem / 3_600;
    let minute = (rem % 3_600) / 60;
    let second = rem % 60;

    // Howard Hinnant civil_from_days algorithm.
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    format!("{year:04}-{m:02}-{d:02}T{hour:02}:{minute:02}:{second:02}Z")
}

fn ensure_parent(path: &Path) -> Result<(), CoreError> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| CoreError::Io(format!("create {}: {e}", parent.display())))?;
    }
    Ok(())
}

fn encode_job_id(job_id: &str) -> Result<String, CoreError> {
    validate_non_empty(job_id, "job_id")?;
    if job_id != job_id.trim()
        || job_id.contains("..")
        || job_id.contains('\\')
        || job_id.contains(':')
        || job_id.chars().any(|c| c.is_whitespace() || c.is_control())
        || job_id
            .split('/')
            .any(|seg| seg.is_empty() || seg == "." || seg == "..")
    {
        return Err(CoreError::Refused(format!(
            "unsafe job_id '{job_id}': contains forbidden path characters"
        )));
    }
    let mut encoded = String::with_capacity(job_id.len() + 8);
    for ch in job_id.chars() {
        match ch {
            '%' => encoded.push_str("%25"),
            '/' => encoded.push_str("%2F"),
            '#' => encoded.push_str("%23"),
            '*' | '?' | '"' | '<' | '>' | '|' => {
                return Err(CoreError::Refused(format!(
                    "unsafe job_id '{job_id}': contains forbidden filename character '{ch}'"
                )));
            }
            c => encoded.push(c),
        }
    }
    if encoded.is_empty() || encoded == "." {
        return Err(CoreError::Refused(format!("unsafe job_id '{job_id}'")));
    }
    Ok(encoded)
}

impl NativeLedgerStore {
    /// Creates a store rooted at `state_dir` for the canonicalized `machine` name.
    pub fn new(state_dir: &Path, machine: &str) -> Result<Self, CoreError> {
        validate_non_empty(machine, "machine")?;
        if machine != machine.trim()
            || machine == "."
            || machine.contains("..")
            || machine.contains('/')
            || machine.contains('\\')
            || machine.contains(':')
        {
            return Err(CoreError::Refused(format!(
                "unsafe machine name '{machine}'"
            )));
        }
        let canon = canon_machine(machine);
        validate_non_empty(&canon, "canonical machine")?;
        Ok(Self {
            state_dir: state_dir.to_path_buf(),
            machine: canon,
        })
    }

    /// Returns `<state_dir>/ledger/<machine>.jsonl`.
    #[must_use]
    pub fn ledger_path(&self) -> PathBuf {
        self.state_dir
            .join("ledger")
            .join(format!("{}.jsonl", self.machine))
    }

    /// Returns `<state_dir>/jobs/done/<safe_id>.json` using collision-free reversible encoding.
    pub fn done_card_path(&self, job_id: &str) -> Result<PathBuf, CoreError> {
        let safe_id = encode_job_id(job_id)?;
        Ok(self
            .state_dir
            .join("jobs")
            .join("done")
            .join(format!("{safe_id}.json")))
    }

    /// Appends a `"start"` lifecycle event to the machine ledger under a file lock.
    #[allow(clippy::too_many_arguments)]
    pub fn record_start(
        &self,
        job_id: &str,
        repo: &str,
        kind: &str,
        lane: &str,
        model: &str,
        attempt: u32,
        started_at: UnixSeconds,
    ) -> Result<(), CoreError> {
        let _ = encode_job_id(job_id)?;
        validate_repo(repo)?;
        validate_non_empty(kind, "kind")?;
        validate_non_empty(lane, "lane")?;
        validate_non_empty(model, "model")?;
        if attempt < 1 {
            return Err(CoreError::Refused(
                "attempt must be greater than or equal to 1".to_string(),
            ));
        }

        let event = json!({
            "event": "start",
            "id": job_id,
            "job": job_id,
            "repo": repo,
            "machine": self.machine,
            "kind": kind,
            "lane": lane,
            "model": model,
            "attempt": attempt,
            "at": started_at,
        });
        let line = serde_json::to_string(&event)
            .map_err(|e| CoreError::Parse(format!("serialize start event: {e}")))?;

        let path = self.ledger_path();
        ensure_parent(&path)?;
        let _lock = FileLock::take(&path, LOCK_WAIT)?;
        line_file::append(&path, std::slice::from_ref(&line))
    }

    /// Atomically persists a done card and appends the matching `"end"` ledger event.
    pub fn record_done(&self, card: &NativeDoneCard) -> Result<JobRow, CoreError> {
        let card_path = self.done_card_path(&card.id)?;
        validate_repo(&card.repo)?;
        validate_non_empty(&card.kind, "kind")?;
        validate_non_empty(&card.lane, "lane")?;
        validate_non_empty(&card.model, "model")?;
        validate_non_empty(&card.outcome, "outcome")?;
        validate_non_negative_finite(card.cost_usd, "cost_usd")?;
        validate_non_negative_finite(card.seconds, "seconds")?;

        let normalized_checks: Vec<NativeCheckRecord> = card
            .checks
            .iter()
            .map(|c| NativeCheckRecord {
                name: c.name.clone(),
                status: normalize_check_status(&c.status),
                note: c.note.clone(),
            })
            .collect();

        let tokens = match (card.tokens_in, card.tokens_out) {
            (Some(a), Some(b)) => Some(a.saturating_add(b)),
            (Some(a), None) => Some(a),
            (None, Some(b)) => Some(b),
            (None, None) => None,
        };

        let mut card_json = serde_json::to_value(card)
            .map_err(|e| CoreError::Parse(format!("serialize done card: {e}")))?;
        if let Some(obj) = card_json.as_object_mut() {
            obj.insert(
                "checks".to_string(),
                serde_json::to_value(&normalized_checks)
                    .map_err(|e| CoreError::Parse(format!("serialize checks: {e}")))?,
            );
            obj.insert(
                "at".to_string(),
                Value::String(format_rfc3339_utc(card.finished_at)),
            );
            if let Some(tok) = tokens {
                obj.insert("tokens".to_string(), Value::from(tok));
            }
        }

        ensure_parent(&card_path)?;
        {
            let _card_lock = FileLock::take(&card_path, LOCK_WAIT)?;
            state_file::save(&card_path, &card_json)?;
        }

        let event = json!({
            "event": "end",
            "id": card.id,
            "job": card.id,
            "repo": card.repo,
            "title": card.title,
            "machine": self.machine,
            "kind": card.kind,
            "lane": card.lane,
            "model": card.model,
            "outcome": card.outcome,
            "failure_mode": card.failure_mode,
            "failure_class": card.failure_class,
            "pr_url": card.pr_url,
            "files_changed": card.files_changed,
            "loc_changed": card.loc_changed,
            "checks": normalized_checks,
            "tokens_in": card.tokens_in,
            "tokens_out": card.tokens_out,
            "tokens": tokens,
            "cost_usd": card.cost_usd,
            "usd": card.cost_usd,
            "seconds": card.seconds,
            "attempt": card.attempt,
            "rounds": card.rounds,
            "rating": card.rating,
            "handoff_id": card.handoff_id,
            "escalation_step": card.escalation_step,
            "review_fix_loc": card.review_fix_loc,
            "at": card.finished_at,
        });
        let line = serde_json::to_string(&event)
            .map_err(|e| CoreError::Parse(format!("serialize end event: {e}")))?;

        let ledger = self.ledger_path();
        ensure_parent(&ledger)?;
        {
            let _ledger_lock = FileLock::take(&ledger, LOCK_WAIT)?;
            line_file::append(&ledger, std::slice::from_ref(&line))?;
        }

        Ok(row_from_ledger(&event))
    }

    /// Reads and parses all non-empty JSONL events from `ledger_path()`.
    ///
    /// Returns an empty vector if the ledger file does not exist yet.
    pub fn read_events(&self) -> Result<Vec<Value>, CoreError> {
        let path = self.ledger_path();
        if !path.exists() {
            return Ok(Vec::new());
        }
        let lines = line_file::read(&path)?;
        let mut events = Vec::new();
        for (line_no, line) in &lines {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let val: Value = serde_json::from_str(trimmed).map_err(|e| {
                CoreError::Parse(format!(
                    "parse ledger event at line {line_no} in {}: {e}",
                    path.display()
                ))
            })?;
            events.push(val);
        }
        Ok(events)
    }
}
