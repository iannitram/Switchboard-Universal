//! Pure-Rust active in-flight job monitor and stale-run detector (`fleet-rust`).
//!
//! Answers `fleet status` by scanning `<state_dir>/ledger/*.jsonl` lifecycle
//! events and `<state_dir>/jobs/done/*.json` done cards without spawning Python.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::abilities::canon_machine;
use crate::clock::UnixSeconds;
use crate::fleet_native::ledger::NativeDoneCard;
use crate::line_file;
use crate::loadouts::MachineLoadout;
use crate::CoreError;

/// Default elapsed runtime threshold (seconds) after which an active job is marked stale.
pub const DEFAULT_STALE_RUN_SECS: i64 = 3_600;

/// Health classification for an active (unclosed) fleet job.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActiveJobHealth {
    /// Job is running within `stale_after_secs` on a non-silent machine.
    Healthy,
    /// Job has been running at least `stale_after_secs` without an `end` event or done card.
    StaleTimeout,
    /// `active_loadouts` was provided and the job's machine is missing or silent.
    SilentMachine,
    /// Job `started_at` timestamp is in the future relative to `now`.
    ClockSkew,
}

impl ActiveJobHealth {
    /// Returns `true` when the job requires operator attention (any non-healthy status).
    #[must_use]
    pub fn is_stale(self) -> bool {
        !matches!(self, Self::Healthy)
    }
}

/// Snapshot of a single in-flight fleet job derived from ledger lifecycle events.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActiveFleetJob {
    pub id: String,
    pub machine: String,
    pub repo: String,
    pub kind: String,
    pub lane: String,
    pub model: String,
    pub started_at: UnixSeconds,
    pub elapsed_secs: i64,
    pub health: ActiveJobHealth,
}

/// Aggregated status report across all discovered machine ledgers and done cards.
///
/// `stale_count` counts every active job whose `health` is not [`ActiveJobHealth::Healthy`]
/// (`StaleTimeout`, `SilentMachine`, or `ClockSkew`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NativeFleetStatus {
    pub scanned_machines: Vec<String>,
    pub active_jobs: Vec<ActiveFleetJob>,
    pub stale_count: usize,
    pub completed_count: usize,
    pub failed_done_count: usize,
}

#[derive(Debug, Clone)]
struct StartRecord {
    id: String,
    machine: String,
    repo: String,
    kind: String,
    lane: String,
    model: String,
    started_at: UnixSeconds,
}

fn validate_machine_stem(stem: &str) -> Result<String, CoreError> {
    if stem.trim().is_empty()
        || stem != stem.trim()
        || stem == "."
        || stem.contains("..")
        || stem.contains('/')
        || stem.contains('\\')
        || stem.contains(':')
        || stem.chars().any(char::is_control)
    {
        return Err(CoreError::Refused(format!(
            "unsafe ledger machine stem '{stem}'"
        )));
    }
    let canon = canon_machine(stem);
    if canon.trim().is_empty() || canon.chars().any(char::is_control) {
        return Err(CoreError::Refused(format!(
            "invalid canonical machine for ledger stem '{stem}'"
        )));
    }
    Ok(canon)
}

fn is_ignored_filename(name: &str) -> bool {
    name.starts_with('.') || name.ends_with(".lock") || name.ends_with(".tmp")
}

fn is_failed_outcome(outcome: &str) -> bool {
    !matches!(
        outcome.trim().to_ascii_lowercase().as_str(),
        "pass" | "passed" | "ok" | "good" | "success" | "succeeded"
    )
}

fn load_done_cards(
    state_dir: &Path,
) -> Result<(BTreeMap<String, UnixSeconds>, usize, usize), CoreError> {
    let done_dir = state_dir.join("jobs").join("done");
    if !done_dir.exists() {
        return Ok((BTreeMap::new(), 0, 0));
    }

    let mut entries = Vec::new();
    for entry in fs::read_dir(&done_dir)
        .map_err(|e| CoreError::Io(format!("read done dir {}: {e}", done_dir.display())))?
    {
        let entry = entry
            .map_err(|e| CoreError::Io(format!("iterate done dir {}: {e}", done_dir.display())))?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if is_ignored_filename(&name) || !name.ends_with(".json") {
            continue;
        }
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        entries.push(path);
    }
    entries.sort();

    let mut done_times: BTreeMap<String, UnixSeconds> = BTreeMap::new();
    let mut completed_count = 0usize;
    let mut failed_done_count = 0usize;

    for path in entries {
        let raw = fs::read_to_string(&path)
            .map_err(|e| CoreError::Io(format!("read done card {}: {e}", path.display())))?;
        let card: NativeDoneCard = serde_json::from_str(&raw)
            .map_err(|e| CoreError::Parse(format!("parse done card {}: {e}", path.display())))?;
        completed_count += 1;
        if is_failed_outcome(&card.outcome) {
            failed_done_count += 1;
        }
        done_times
            .entry(card.id)
            .and_modify(|prev| {
                if card.finished_at > *prev {
                    *prev = card.finished_at;
                }
            })
            .or_insert(card.finished_at);
    }

    Ok((done_times, completed_count, failed_done_count))
}

fn event_id(val: &Value) -> Option<&str> {
    val.get("id")
        .and_then(Value::as_str)
        .or_else(|| val.get("job").and_then(Value::as_str))
        .filter(|s| !s.trim().is_empty())
}

fn event_str(val: &Value, key: &str) -> String {
    val.get(key)
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}

/// Scans `<state_dir>/ledger/*.jsonl` and `<state_dir>/jobs/done/*.json` to report active
/// jobs and stale-run health classifications.
///
/// Health precedence for each open job:
/// 1. `started_at > now` -> [`ActiveJobHealth::ClockSkew`] (`elapsed_secs = 0`)
/// 2. `active_loadouts` is `Some(list)` and machine is absent or silent -> [`ActiveJobHealth::SilentMachine`]
/// 3. `now - started_at >= stale_after_secs` -> [`ActiveJobHealth::StaleTimeout`]
/// 4. Otherwise -> [`ActiveJobHealth::Healthy`]
///
/// All non-healthy jobs (`StaleTimeout`, `SilentMachine`, `ClockSkew`) increment `stale_count`.
pub fn inspect_fleet_status(
    state_dir: &Path,
    active_loadouts: Option<&[MachineLoadout]>,
    now: UnixSeconds,
    stale_after_secs: i64,
) -> Result<NativeFleetStatus, CoreError> {
    if stale_after_secs <= 0 {
        return Err(CoreError::Refused(
            "stale_after_secs must be greater than 0".to_string(),
        ));
    }

    let (done_times, completed_count, failed_done_count) = load_done_cards(state_dir)?;

    let ledger_dir = state_dir.join("ledger");
    if !ledger_dir.exists() {
        return Ok(NativeFleetStatus {
            scanned_machines: Vec::new(),
            active_jobs: Vec::new(),
            stale_count: 0,
            completed_count,
            failed_done_count,
        });
    }

    let mut ledger_files = Vec::new();
    for entry in fs::read_dir(&ledger_dir)
        .map_err(|e| CoreError::Io(format!("read ledger dir {}: {e}", ledger_dir.display())))?
    {
        let entry = entry.map_err(|e| {
            CoreError::Io(format!("iterate ledger dir {}: {e}", ledger_dir.display()))
        })?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if is_ignored_filename(&name) || !name.ends_with(".jsonl") {
            continue;
        }
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .ok_or_else(|| CoreError::Refused(format!("invalid ledger filename '{name}'")))?;
        let machine = validate_machine_stem(stem)?;
        ledger_files.push((machine, path));
    }
    ledger_files.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));

    let mut scanned_set = BTreeSet::new();
    let mut starts: BTreeMap<(String, String), StartRecord> = BTreeMap::new();
    let mut ends: BTreeMap<(String, String), UnixSeconds> = BTreeMap::new();

    for (machine, path) in ledger_files {
        if !scanned_set.insert(machine.clone()) {
            return Err(CoreError::Refused(format!(
                "duplicate canonical machine '{machine}' in ledger directory ({})",
                path.display()
            )));
        }
        let lines = line_file::read(&path)?;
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
            let Some(kind_ev) = val.get("event").and_then(Value::as_str) else {
                continue;
            };
            let Some(id) = event_id(&val) else {
                continue;
            };
            let at = val.get("at").and_then(Value::as_i64).ok_or_else(|| {
                CoreError::Parse(format!(
                    "missing integer 'at' timestamp at line {line_no} in {}",
                    path.display()
                ))
            })?;
            let key = (machine.clone(), id.to_string());
            match kind_ev {
                "start" => {
                    let rec = StartRecord {
                        id: id.to_string(),
                        machine: machine.clone(),
                        repo: event_str(&val, "repo"),
                        kind: event_str(&val, "kind"),
                        lane: event_str(&val, "lane"),
                        model: event_str(&val, "model"),
                        started_at: at,
                    };
                    starts
                        .entry(key)
                        .and_modify(|prev| {
                            if rec.started_at >= prev.started_at {
                                *prev = rec.clone();
                            }
                        })
                        .or_insert(rec);
                }
                "end" => {
                    ends.entry(key)
                        .and_modify(|prev| {
                            if at > *prev {
                                *prev = at;
                            }
                        })
                        .or_insert(at);
                }
                _ => {}
            }
        }
    }

    let mut active_jobs = Vec::new();
    let mut stale_count = 0usize;

    for (key, start) in starts {
        if let Some(ended_at) = ends.get(&key) {
            if *ended_at >= start.started_at {
                continue;
            }
        }
        if let Some(done_at) = done_times.get(&start.id) {
            if *done_at >= start.started_at {
                continue;
            }
        }

        let (elapsed_secs, health) = if start.started_at > now {
            (0, ActiveJobHealth::ClockSkew)
        } else {
            let elapsed = now.saturating_sub(start.started_at);
            let machine_live = active_loadouts.is_none_or(|list| {
                list.iter()
                    .any(|m| canon_machine(&m.machine) == start.machine && !m.is_silent(now))
            });
            let h = if !machine_live {
                ActiveJobHealth::SilentMachine
            } else if elapsed >= stale_after_secs {
                ActiveJobHealth::StaleTimeout
            } else {
                ActiveJobHealth::Healthy
            };
            (elapsed, h)
        };

        if health.is_stale() {
            stale_count += 1;
        }

        active_jobs.push(ActiveFleetJob {
            id: start.id,
            machine: start.machine,
            repo: start.repo,
            kind: start.kind,
            lane: start.lane,
            model: start.model,
            started_at: start.started_at,
            elapsed_secs,
            health,
        });
    }

    active_jobs.sort_by(|a, b| {
        a.started_at
            .cmp(&b.started_at)
            .then_with(|| a.machine.cmp(&b.machine))
            .then_with(|| a.id.cmp(&b.id))
    });

    Ok(NativeFleetStatus {
        scanned_machines: scanned_set.into_iter().collect(),
        active_jobs,
        stale_count,
        completed_count,
        failed_done_count,
    })
}
