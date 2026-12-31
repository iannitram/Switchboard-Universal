//! Pure-Rust fleet job picker (`IT-3` `never_on`) and done-card failure classifier (`AUTO-9`).

use crate::abilities::{canon_machine, AbilitiesIndex};
use crate::CoreError;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NativeJobCandidate {
    pub id: String,
    pub kind: String,
    pub repo: String,
    #[serde(default)]
    pub needs: Vec<String>,
    #[serde(default)]
    pub never_on: Vec<String>,
    #[serde(default)]
    pub not_on: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum PickDecision {
    Picked {
        job_id: String,
        lane: String,
        model: String,
    },
    NoBudget {
        exit_code: i32,
        tried_lanes: Vec<String>,
    },
    EmptyQueue {
        exit_code: i32,
    },
    UnmetNeeds {
        exit_code: i32,
        job_id: String,
        missing: Vec<String>,
    },
}

impl PickDecision {
    #[must_use]
    pub fn exit_code(&self) -> i32 {
        match self {
            Self::Picked { .. } => 0,
            Self::NoBudget { exit_code, .. }
            | Self::EmptyQueue { exit_code }
            | Self::UnmetNeeds { exit_code, .. } => *exit_code,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NativeFailureClass {
    CleanPass,
    FleetError,
    CodingFailure,
}

const FLEET_ERROR_MODES: &[&str] = &[
    "rate_limit",
    "rate-limit",
    "429",
    "lock_timeout",
    "lock-timeout",
    "timeout",
    "transport",
    "network",
    "auth",
    "budget_brake",
    "spawn_error",
    "bad_json",
];

#[must_use]
pub fn classify_done_card(outcome: &str, failure_mode: Option<&str>) -> NativeFailureClass {
    let out = outcome.trim().to_ascii_lowercase();
    let mode = failure_mode
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_default();
    if FLEET_ERROR_MODES.contains(&mode.as_str()) || FLEET_ERROR_MODES.contains(&out.as_str()) {
        return NativeFailureClass::FleetError;
    }
    if matches!(out.as_str(), "pass" | "ok" | "done") && mode.is_empty() {
        return NativeFailureClass::CleanPass;
    }
    NativeFailureClass::CodingFailure
}

pub fn pick_next_job(
    this_machine: &str,
    in_quiet_hours: bool,
    available_needs: &[String],
    allowed_lanes: &[String],
    abilities: &AbilitiesIndex,
    queue: &[NativeJobCandidate],
) -> Result<PickDecision, CoreError> {
    if this_machine.trim().is_empty() || this_machine.chars().any(char::is_control) {
        return Err(CoreError::Refused("this_machine must be non-empty".into()));
    }
    let canon_this = canon_machine(this_machine);
    let mut tried_lanes: Vec<String> = Vec::new();
    let mut first_unmet: Option<(String, Vec<String>)> = None;

    for job in queue {
        if job.id.trim().is_empty()
            || job.kind.trim().is_empty()
            || job.repo.trim().is_empty()
            || job.id.chars().any(char::is_control)
            || job.kind.chars().any(char::is_control)
            || job.repo.chars().any(char::is_control)
        {
            return Err(CoreError::Refused(
                "job id, kind, and repo must be non-empty without control characters".into(),
            ));
        }
        if abilities.get(&job.kind).is_none() {
            return Err(CoreError::Refused(format!(
                "unknown job kind: {}",
                job.kind
            )));
        }
    }

    for job in queue {
        if job.never_on.iter().any(|m| canon_machine(m) == canon_this) {
            continue;
        }
        if in_quiet_hours && job.not_on.iter().any(|m| canon_machine(m) == canon_this) {
            continue;
        }
        let Some(ability) = abilities.get(&job.kind) else {
            return Err(CoreError::Refused(format!(
                "unknown job kind: {}",
                job.kind
            )));
        };

        let mut missing = Vec::new();
        for need in ability.needs.iter().chain(job.needs.iter()) {
            let trimmed = need.trim();
            if !trimmed.is_empty()
                && !available_needs.iter().any(|h| h.trim() == trimmed)
                && !missing.iter().any(|m| m == trimmed)
            {
                missing.push(trimmed.to_string());
            }
        }
        if !missing.is_empty() {
            if first_unmet.is_none() {
                first_unmet = Some((job.id.clone(), missing));
            }
            continue;
        }

        let candidate_lanes: Vec<String> = if !ability.first.is_empty() {
            ability.first.clone()
        } else {
            abilities
                .models
                .get(&ability.id)
                .map(|m| m.keys().cloned().collect())
                .unwrap_or_default()
        };

        for lane in &candidate_lanes {
            if let Some(model) = abilities.model(&ability.id, lane) {
                if allowed_lanes.iter().any(|a| a.trim() == lane) {
                    return Ok(PickDecision::Picked {
                        job_id: job.id.clone(),
                        lane: lane.clone(),
                        model: model.to_string(),
                    });
                }
                if !tried_lanes.iter().any(|s| s == lane) {
                    tried_lanes.push(lane.clone());
                }
            }
        }
    }

    if !tried_lanes.is_empty() {
        Ok(PickDecision::NoBudget {
            exit_code: 3,
            tried_lanes,
        })
    } else if let Some((job_id, missing)) = first_unmet {
        Ok(PickDecision::UnmetNeeds {
            exit_code: 5,
            job_id,
            missing,
        })
    } else {
        Ok(PickDecision::EmptyQueue { exit_code: 4 })
    }
}
