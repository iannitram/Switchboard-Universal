//! Pure-Rust picked-lane execution resolver (`fleet-rust`, closing `picked-lane` in `unspecified:`).
//!
//! Decides whether `fleet run` honours the lane and model already chosen by
//! `fleet pick` (`PickedLaneLock`) or re-evaluates/brakes when machine fences,
//! capabilities, or pool budgets forbid the pre-picked lane.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::abilities::AbilitiesIndex;
use crate::fleet_native::budget::{allow_spend, NativePoolBudget};
use crate::fleet_native::pick::{pick_next_job, NativeJobCandidate, PickDecision};
use crate::CoreError;

/// Pre-selected lane and model handed from `fleet pick` into `fleet run`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PickedLaneLock {
    pub job_id: String,
    pub lane: String,
    pub model: String,
}

/// Request parameters for resolving a `fleet run` execution lane.
#[derive(Debug, Clone)]
pub struct PickedLaneRunRequest {
    pub machine: String,
    pub quiet_hours: bool,
    pub machine_needs: Vec<String>,
    pub allowed_lanes: Vec<String>,
    pub job: NativeJobCandidate,
    pub picked: Option<PickedLaneLock>,
    pub allow_repick_on_brake: bool,
}

/// Outcome of resolving `fleet run` with an optional pre-picked lane lock.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum PickedLaneDecision {
    /// Pre-picked lane passed machine fences, ability checks, model parity, and budget gates.
    HonouredPicked {
        job_id: String,
        lane: String,
        model: String,
    },
    /// Pre-picked lane was braked or disallowed and `allow_repick_on_brake` was `false` (exit 75).
    BrakedPickedLane {
        job_id: String,
        picked_lane: String,
        reason: String,
    },
    /// Pre-picked lane could not run and was re-evaluated through `pick_next_job`.
    Repicked { decision: PickDecision },
    /// No pre-picked lane was supplied; selected fresh via `pick_next_job`.
    FreshPicked { decision: PickDecision },
}

impl PickedLaneDecision {
    /// Process exit code matching `fleet run` / `fleet pick` conventions (`0`, `3`, `4`, `5`, `75`).
    #[must_use]
    pub fn exit_code(&self) -> i32 {
        match self {
            Self::HonouredPicked { .. } => 0,
            Self::BrakedPickedLane { .. } => 75,
            Self::Repicked { decision } | Self::FreshPicked { decision } => decision.exit_code(),
        }
    }
}

fn validate_non_empty_clean(label: &str, val: &str) -> Result<(), CoreError> {
    if val.trim().is_empty() || val != val.trim() || val.chars().any(char::is_control) {
        return Err(CoreError::Refused(format!(
            "invalid {label} `{val}`: must be non-empty trimmed text without control characters"
        )));
    }
    Ok(())
}

fn unbraked_allowed_lanes(
    allowed_lanes: &[String],
    pool_budgets: &BTreeMap<String, NativePoolBudget>,
) -> Vec<String> {
    allowed_lanes
        .iter()
        .filter(|lane| {
            pool_budgets
                .get(lane.as_str())
                .is_none_or(|b| allow_spend(b).is_ok())
        })
        .cloned()
        .collect()
}

/// Resolves the execution lane for `req.job`, honouring `req.picked` whenever
/// machine `never_on`/`not_on` fences, `needs`, `abilities` model parity,
/// `allowed_lanes`, and `pool_budgets` allow it.
pub fn resolve_picked_lane_run(
    req: &PickedLaneRunRequest,
    abilities: &AbilitiesIndex,
    pool_budgets: &BTreeMap<String, NativePoolBudget>,
) -> Result<PickedLaneDecision, CoreError> {
    validate_non_empty_clean("machine", &req.machine)?;
    validate_non_empty_clean("job.id", &req.job.id)?;
    validate_non_empty_clean("job.kind", &req.job.kind)?;
    validate_non_empty_clean("job.repo", &req.job.repo)?;

    let Some(lock) = &req.picked else {
        let open_lanes = unbraked_allowed_lanes(&req.allowed_lanes, pool_budgets);
        let decision = pick_next_job(
            &req.machine,
            req.quiet_hours,
            &req.machine_needs,
            &open_lanes,
            abilities,
            std::slice::from_ref(&req.job),
        )?;
        return Ok(PickedLaneDecision::FreshPicked { decision });
    };

    validate_non_empty_clean("picked.job_id", &lock.job_id)?;
    validate_non_empty_clean("picked.lane", &lock.lane)?;
    validate_non_empty_clean("picked.model", &lock.model)?;

    if lock.job_id != req.job.id {
        return Err(CoreError::Refused(format!(
            "picked lane lock job_id `{}` does not match target job `{}`",
            lock.job_id, req.job.id
        )));
    }

    // First check machine fences (IT-3 never_on / quiet-hours not_on), machine needs,
    // and abilities index support for the pre-picked lane itself.
    let single_lane = [lock.lane.clone()];
    let probe = pick_next_job(
        &req.machine,
        req.quiet_hours,
        &req.machine_needs,
        &single_lane,
        abilities,
        std::slice::from_ref(&req.job),
    )?;

    match probe {
        PickDecision::Picked {
            job_id,
            lane,
            model,
        } => {
            if lock.model != model {
                return Err(CoreError::Refused(format!(
                    "picked model `{}` does not match configured model `{model}` for kind `{}` on lane `{lane}`",
                    lock.model, req.job.kind
                )));
            }

            let lane_allowed = req.allowed_lanes.iter().any(|l| l == &lane);
            let budget_ok = pool_budgets
                .get(&lane)
                .is_none_or(|b| allow_spend(b).is_ok());

            if lane_allowed && budget_ok {
                return Ok(PickedLaneDecision::HonouredPicked {
                    job_id,
                    lane,
                    model,
                });
            }

            if !req.allow_repick_on_brake {
                let reason = if !lane_allowed {
                    format!("picked lane `{lane}` is not in allowed_lanes")
                } else {
                    format!("picked lane `{lane}` is over budget pace (exit 75)")
                };
                return Ok(PickedLaneDecision::BrakedPickedLane {
                    job_id,
                    picked_lane: lane,
                    reason,
                });
            }

            let fallback_lanes: Vec<String> =
                unbraked_allowed_lanes(&req.allowed_lanes, pool_budgets)
                    .into_iter()
                    .filter(|l| l != &lane)
                    .collect();
            let decision = pick_next_job(
                &req.machine,
                req.quiet_hours,
                &req.machine_needs,
                &fallback_lanes,
                abilities,
                std::slice::from_ref(&req.job),
            )?;
            Ok(PickedLaneDecision::Repicked { decision })
        }
        PickDecision::EmptyQueue { .. } | PickDecision::UnmetNeeds { .. } => {
            // Machine fence (never_on / not_on) or unmet machine needs cannot be bypassed by repicking lanes.
            Ok(PickedLaneDecision::Repicked { decision: probe })
        }
        PickDecision::NoBudget { .. } => {
            if !req.allow_repick_on_brake {
                return Err(CoreError::Refused(format!(
                    "picked lane `{}` is not configured for job kind `{}`",
                    lock.lane, req.job.kind
                )));
            }
            let open_lanes = unbraked_allowed_lanes(&req.allowed_lanes, pool_budgets);
            let decision = pick_next_job(
                &req.machine,
                req.quiet_hours,
                &req.machine_needs,
                &open_lanes,
                abilities,
                std::slice::from_ref(&req.job),
            )?;
            Ok(PickedLaneDecision::Repicked { decision })
        }
    }
}
