//! Legacy fleet dashboard parity auditor and dated owner-approval retirement gate (Wave 53).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::abilities::canon_machine;
use crate::error::CoreError;

/// Date of the run rule forbidding retirement of the fleet dashboard without a newer owner yes.
pub const RUN_RULE_NEVER_RETIRE_DATE: &str = "2026-11-08";

/// Canonical machine that must achieve dashboard parity before any other machine or global retirement.
pub const INITIAL_PARITY_MACHINE: &str = "strix-halo";

/// Dashboard surfaces that must pass parity verification prior to retirement.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DashboardSurface {
    Sky,
    Waiting,
    Reports,
    Budget,
    Loadout,
    Frontdoor,
}

impl DashboardSurface {
    /// Human-readable surface key matching its serialized name.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Sky => "sky",
            Self::Waiting => "waiting",
            Self::Reports => "reports",
            Self::Budget => "budget",
            Self::Loadout => "loadout",
            Self::Frontdoor => "frontdoor",
        }
    }
}

/// Complete ordered list of dashboard surfaces required for parity sign-off.
pub const REQUIRED_SURFACES: &[DashboardSurface] = &[
    DashboardSurface::Sky,
    DashboardSurface::Waiting,
    DashboardSurface::Reports,
    DashboardSurface::Budget,
    DashboardSurface::Loadout,
    DashboardSurface::Frontdoor,
];

/// Reported parity status for a single dashboard surface on a machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SurfaceStatus {
    pub surface: DashboardSurface,
    pub parity_verified: bool,
    pub age_minutes: Option<i64>,
    pub blocking_gap: Option<String>,
}

/// Result of auditing all required dashboard surfaces for one machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParityAuditReport {
    pub machine: String,
    pub max_age_minutes: i64,
    pub ready: bool,
    pub missing_surfaces: Vec<DashboardSurface>,
    pub stale_surfaces: Vec<DashboardSurface>,
    pub gaps: Vec<(DashboardSurface, String)>,
}

/// Scope for retiring the legacy fleet dashboard.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RetirementScope {
    MachineOnly(String),
    Everywhere,
}

/// Explicit owner re-confirmation required to override the `2026-11-08` never-retire rule.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OwnerRetirementApproval {
    pub approved_date: String,
    pub confirmed_yes_again: bool,
    pub scope: RetirementScope,
}

fn validate_machine_name(machine: &str) -> Result<String, CoreError> {
    let trimmed = machine.trim();
    if trimmed.is_empty() {
        return Err(CoreError::Refused(
            "dashboard machine name must not be empty".to_string(),
        ));
    }
    if trimmed.chars().any(char::is_control) {
        return Err(CoreError::Refused(
            "dashboard machine name must not contain control characters".to_string(),
        ));
    }
    let canon = canon_machine(trimmed);
    Ok(canon)
}

fn is_leap_year(year: u32) -> bool {
    (year.is_multiple_of(4) && !year.is_multiple_of(100)) || year.is_multiple_of(400)
}

fn days_in_month(year: u32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap_year(year) => 29,
        2 => 28,
        _ => 0,
    }
}

fn is_valid_iso_date(date: &str) -> bool {
    let bytes = date.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return false;
    }
    let year_s = &date[0..4];
    let month_s = &date[5..7];
    let day_s = &date[8..10];
    if !year_s.bytes().all(|b| b.is_ascii_digit())
        || !month_s.bytes().all(|b| b.is_ascii_digit())
        || !day_s.bytes().all(|b| b.is_ascii_digit())
    {
        return false;
    }
    let Ok(year) = year_s.parse::<u32>() else {
        return false;
    };
    let Ok(month) = month_s.parse::<u32>() else {
        return false;
    };
    let Ok(day) = day_s.parse::<u32>() else {
        return false;
    };
    if year == 0 || !(1..=12).contains(&month) {
        return false;
    }
    let max_day = days_in_month(year, month);
    day >= 1 && day <= max_day
}

/// Evaluate whether all required dashboard surfaces on `machine` meet parity and freshness rules.
pub fn evaluate_dashboard_parity(
    machine: &str,
    max_age_minutes: i64,
    statuses: &[SurfaceStatus],
) -> Result<ParityAuditReport, CoreError> {
    let canon = validate_machine_name(machine)?;
    if max_age_minutes <= 0 {
        return Err(CoreError::Refused(
            "max_age_minutes must be greater than zero".to_string(),
        ));
    }

    let mut by_surface: BTreeMap<DashboardSurface, &SurfaceStatus> = BTreeMap::new();
    for status in statuses {
        if by_surface.insert(status.surface, status).is_some() {
            return Err(CoreError::Refused(format!(
                "duplicate status entry for surface '{}'",
                status.surface.as_str()
            )));
        }
    }

    let mut missing_surfaces = Vec::new();
    let mut stale_surfaces = Vec::new();
    let mut gaps = Vec::new();

    for &surface in REQUIRED_SURFACES {
        let Some(status) = by_surface.get(&surface) else {
            missing_surfaces.push(surface);
            continue;
        };

        if !status.parity_verified {
            missing_surfaces.push(surface);
        }

        if let Some(gap) = status
            .blocking_gap
            .as_deref()
            .map(str::trim)
            .filter(|g| !g.is_empty())
        {
            gaps.push((surface, gap.to_string()));
        }

        if status
            .age_minutes
            .is_none_or(|age| age < 0 || age > max_age_minutes)
        {
            stale_surfaces.push(surface);
        }
    }

    let ready = missing_surfaces.is_empty() && stale_surfaces.is_empty() && gaps.is_empty();

    Ok(ParityAuditReport {
        machine: canon,
        max_age_minutes,
        ready,
        missing_surfaces,
        stale_surfaces,
        gaps,
    })
}

fn is_report_structurally_ready(report: &ParityAuditReport) -> bool {
    report.ready
        && report.max_age_minutes > 0
        && report.missing_surfaces.is_empty()
        && report.stale_surfaces.is_empty()
        && report.gaps.is_empty()
}

/// Enforce all safety gates required before retiring the legacy fleet dashboard.
pub fn check_retirement_gate(
    target_scope: &RetirementScope,
    reports: &[ParityAuditReport],
    approval: Option<&OwnerRetirementApproval>,
) -> Result<(), CoreError> {
    let Some(app) = approval else {
        return Err(CoreError::Refused(
            "dashboard retirement requires explicit owner approval".to_string(),
        ));
    };

    if !app.confirmed_yes_again {
        return Err(CoreError::Refused(
            "dashboard retirement requires confirmed_yes_again = true".to_string(),
        ));
    }

    if !is_valid_iso_date(&app.approved_date) {
        return Err(CoreError::Refused(format!(
            "invalid owner approval date '{}'; expected YYYY-MM-DD",
            app.approved_date
        )));
    }

    if app.approved_date.as_str() <= RUN_RULE_NEVER_RETIRE_DATE {
        return Err(CoreError::Refused(format!(
            "approval date '{}' must be strictly after run rule date '{}'",
            app.approved_date, RUN_RULE_NEVER_RETIRE_DATE
        )));
    }

    let mut by_machine: BTreeMap<String, &ParityAuditReport> = BTreeMap::new();
    for report in reports {
        let canon = validate_machine_name(&report.machine)?;
        if by_machine.insert(canon.clone(), report).is_some() {
            return Err(CoreError::Refused(format!(
                "duplicate parity audit report for machine '{canon}'"
            )));
        }
    }

    match target_scope {
        RetirementScope::MachineOnly(target_machine) => {
            let canon_target = validate_machine_name(target_machine)?;

            let scope_ok = match &app.scope {
                RetirementScope::Everywhere => true,
                RetirementScope::MachineOnly(approved_machine) => {
                    let canon_approved = validate_machine_name(approved_machine)?;
                    canon_approved == canon_target
                }
            };
            if !scope_ok {
                return Err(CoreError::Refused(format!(
                    "owner approval scope does not cover machine '{canon_target}'"
                )));
            }

            if canon_target != INITIAL_PARITY_MACHINE {
                let initial_ready = by_machine
                    .get(INITIAL_PARITY_MACHINE)
                    .is_some_and(|report| is_report_structurally_ready(report));
                if !initial_ready {
                    return Err(CoreError::Refused(format!(
                        "'{INITIAL_PARITY_MACHINE}' must pass dashboard parity before retiring '{canon_target}'"
                    )));
                }
            }

            let target_report = by_machine.get(&canon_target).ok_or_else(|| {
                CoreError::Refused(format!(
                    "missing parity audit report for machine '{canon_target}'"
                ))
            })?;
            if !is_report_structurally_ready(target_report) {
                return Err(CoreError::Refused(format!(
                    "dashboard parity audit for machine '{canon_target}' is not ready"
                )));
            }
            Ok(())
        }
        RetirementScope::Everywhere => {
            if !matches!(app.scope, RetirementScope::Everywhere) {
                return Err(CoreError::Refused(
                    "retiring the dashboard everywhere requires everywhere owner approval"
                        .to_string(),
                ));
            }
            if by_machine.is_empty() {
                return Err(CoreError::Refused(
                    "retiring the dashboard everywhere requires at least one parity audit report"
                        .to_string(),
                ));
            }
            let initial_ready = by_machine
                .get(INITIAL_PARITY_MACHINE)
                .is_some_and(|report| is_report_structurally_ready(report));
            if !initial_ready {
                return Err(CoreError::Refused(format!(
                    "'{INITIAL_PARITY_MACHINE}' must be present and ready before retiring everywhere"
                )));
            }
            for (canon, report) in &by_machine {
                if !is_report_structurally_ready(report) {
                    return Err(CoreError::Refused(format!(
                        "machine '{canon}' is not ready for dashboard retirement"
                    )));
                }
            }
            Ok(())
        }
    }
}
