//! Rollup aggregation for job reports across pools and projects (`REP-3`).
//!
//! Validates report identifiers and numeric cost/duration fields before
//! aggregating spend, outcomes, unverified flags, and work-tree moves.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::reports::{filter as filter_reports, Filter, Report, NO_CHECKS};
use crate::CoreError;

const UNASSIGNED: &str = "unassigned";
const MICRO_SCALE: f64 = 1_000_000.0;

/// Aggregated spend and runtime metrics for a single compute pool.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PoolSpendSummary {
    pub pool: String,
    pub report_count: usize,
    pub tokens: u64,
    pub usd: f64,
    pub seconds: f64,
}

/// Aggregated outcome and verification counts for a single project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectOutcomeSummary {
    pub project: String,
    pub total: usize,
    pub passed: usize,
    pub failed: usize,
    pub unverified_reports: usize,
    pub total_moves: usize,
}

/// Complete rollup across a set of (optionally filtered) job reports.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReportsRollup {
    pub total_reports: usize,
    pub total_tokens: u64,
    pub total_usd: f64,
    pub total_seconds: f64,
    pub total_moves: usize,
    pub unverified_report_ids: Vec<String>,
    pub by_pool: BTreeMap<String, PoolSpendSummary>,
    pub by_project: BTreeMap<String, ProjectOutcomeSummary>,
}

/// Returns `true` when a report contains unverified checks or outcome.
#[must_use]
pub fn is_report_unverified(report: &Report) -> bool {
    if !report.not_checked.is_empty() {
        return true;
    }
    if report.outcome.trim().eq_ignore_ascii_case("unverified") {
        return true;
    }
    let no_checks_lower = NO_CHECKS.to_ascii_lowercase();
    report.checked.iter().any(|line| {
        let lower = line.to_ascii_lowercase();
        lower.contains("unverified") || lower.contains(&no_checks_lower)
    })
}

fn round_micro(value: f64) -> f64 {
    let rounded = (value * MICRO_SCALE).round() / MICRO_SCALE;
    if rounded == 0.0 {
        0.0
    } else {
        rounded
    }
}

fn normalize_bucket(value: Option<&str>) -> String {
    match value.map(str::trim) {
        Some(s) if !s.is_empty() => s.to_string(),
        _ => UNASSIGNED.to_string(),
    }
}

fn validate_non_negative_finite(
    value: Option<f64>,
    field: &str,
    id: &str,
) -> Result<f64, CoreError> {
    match value {
        None => Ok(0.0),
        Some(v) if !v.is_finite() => Err(CoreError::Refused(format!(
            "report '{id}' has non-finite {field}: {v}"
        ))),
        Some(v) if v < 0.0 => Err(CoreError::Refused(format!(
            "report '{id}' has negative {field}: {v}"
        ))),
        Some(v) => Ok(if v == 0.0 { 0.0 } else { v }),
    }
}

fn validate_report_id(id: &str) -> Result<(), CoreError> {
    if id.trim().is_empty() {
        return Err(CoreError::Refused(
            "report id must not be empty".to_string(),
        ));
    }
    if id.chars().any(char::is_control) {
        return Err(CoreError::Refused(format!(
            "report id contains control characters: {id:?}"
        )));
    }
    Ok(())
}

fn add_checked_finite(acc: f64, delta: f64, field: &str) -> Result<f64, CoreError> {
    let next = acc + delta;
    if !next.is_finite() {
        return Err(CoreError::Refused(format!(
            "accumulated {field} overflowed finite f64 range"
        )));
    }
    Ok(next)
}

fn classify_outcome(report: &Report) -> (bool, bool) {
    if report.failure_mode.is_some() {
        return (false, true);
    }
    match report.outcome.trim().to_ascii_lowercase().as_str() {
        "pass" | "passed" | "ok" | "done" | "merged" => (true, false),
        "fail" | "failed" | "error" | "refused" => (false, true),
        _ => (false, false),
    }
}

/// Aggregates spend, outcomes, unverified status, and move counts over `reports`.
///
/// When `filter` is `Some(f)`, applies [`crate::reports::filter`] before validating
/// and aggregating. Numeric USD and second totals are rounded to micro-units
/// (`1e-6`) for deterministic equality across platforms.
pub fn rollup_reports(
    reports: &[Report],
    filter: Option<&Filter>,
) -> Result<ReportsRollup, CoreError> {
    let selected: Vec<&Report> = match filter {
        Some(f) => filter_reports(reports, f),
        None => reports.iter().collect(),
    };

    let mut total_tokens: u64 = 0;
    let mut total_usd: f64 = 0.0;
    let mut total_seconds: f64 = 0.0;
    let mut total_moves: usize = 0;
    let mut seen_ids = BTreeSet::new();
    let mut unverified_ids = BTreeSet::new();
    let mut by_pool: BTreeMap<String, PoolSpendSummary> = BTreeMap::new();
    let mut by_project: BTreeMap<String, ProjectOutcomeSummary> = BTreeMap::new();

    for report in &selected {
        validate_report_id(&report.id)?;
        if !seen_ids.insert(report.id.clone()) {
            return Err(CoreError::Refused(format!(
                "duplicate report id '{}' in rollup",
                report.id
            )));
        }
        let usd = validate_non_negative_finite(report.cost.usd, "cost.usd", &report.id)?;
        let seconds =
            validate_non_negative_finite(report.cost.seconds, "cost.seconds", &report.id)?;
        let tokens = report.cost.tokens.unwrap_or(0);
        let moves = report.moves.len();
        let unverified = is_report_unverified(report);
        let (is_passed, is_failed) = classify_outcome(report);

        total_tokens = total_tokens.saturating_add(tokens);
        total_usd = add_checked_finite(total_usd, usd, "total_usd")?;
        total_seconds = add_checked_finite(total_seconds, seconds, "total_seconds")?;
        total_moves = total_moves.saturating_add(moves);

        if unverified {
            unverified_ids.insert(report.id.clone());
        }

        let pool_key = normalize_bucket(report.cost.pool.as_deref());
        let pool_entry = by_pool
            .entry(pool_key.clone())
            .or_insert_with(|| PoolSpendSummary {
                pool: pool_key,
                report_count: 0,
                tokens: 0,
                usd: 0.0,
                seconds: 0.0,
            });
        pool_entry.report_count = pool_entry.report_count.saturating_add(1);
        pool_entry.tokens = pool_entry.tokens.saturating_add(tokens);
        pool_entry.usd = add_checked_finite(pool_entry.usd, usd, "pool.usd")?;
        pool_entry.seconds = add_checked_finite(pool_entry.seconds, seconds, "pool.seconds")?;

        let project_key = normalize_bucket(report.project.as_deref());
        let project_entry =
            by_project
                .entry(project_key.clone())
                .or_insert_with(|| ProjectOutcomeSummary {
                    project: project_key,
                    total: 0,
                    passed: 0,
                    failed: 0,
                    unverified_reports: 0,
                    total_moves: 0,
                });
        project_entry.total = project_entry.total.saturating_add(1);
        if is_passed {
            project_entry.passed = project_entry.passed.saturating_add(1);
        }
        if is_failed {
            project_entry.failed = project_entry.failed.saturating_add(1);
        }
        if unverified {
            project_entry.unverified_reports = project_entry.unverified_reports.saturating_add(1);
        }
        project_entry.total_moves = project_entry.total_moves.saturating_add(moves);
    }

    for summary in by_pool.values_mut() {
        summary.usd = round_micro(summary.usd);
        summary.seconds = round_micro(summary.seconds);
    }

    Ok(ReportsRollup {
        total_reports: selected.len(),
        total_tokens,
        total_usd: round_micro(total_usd),
        total_seconds: round_micro(total_seconds),
        total_moves,
        unverified_report_ids: unverified_ids.into_iter().collect(),
        by_pool,
        by_project,
    })
}
