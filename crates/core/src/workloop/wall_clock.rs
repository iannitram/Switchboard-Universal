//! Per-star wall-clock / quiet-output turn budgets and unverified-check merge gate
//! (`docs/work-loop.md` §6 & §7 Q7).

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::workloop::judge::{CheckValue, RoundJudgment};
use crate::CoreError;

/// Default wall-clock budget for an `easy` star turn (20 minutes).
pub const EASY_WALL_SECS: u64 = 1_200;
/// Default quiet-output timeout for an `easy` star turn (5 minutes).
pub const EASY_QUIET_SECS: u64 = 300;

/// Default wall-clock budget for a `medium` star turn (45 minutes).
pub const MEDIUM_WALL_SECS: u64 = 2_700;
/// Default quiet-output timeout for a `medium` star turn (12 minutes).
pub const MEDIUM_QUIET_SECS: u64 = 720;

/// Default wall-clock budget for a `hard` star turn (90 minutes).
pub const HARD_WALL_SECS: u64 = 5_400;
/// Default quiet-output timeout for a `hard` star turn (20 minutes).
pub const HARD_QUIET_SECS: u64 = 1_200;

/// Wall-clock and quiet-output limits for a single builder turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TurnClockBudget {
    pub max_wall_secs: u64,
    pub max_quiet_secs: u64,
}

impl TurnClockBudget {
    /// Validate that both limits are positive and `max_quiet_secs <= max_wall_secs`.
    pub fn validate(self) -> Result<Self, CoreError> {
        if self.max_wall_secs == 0 || self.max_quiet_secs == 0 {
            return Err(CoreError::Refused(
                "turn clock budgets must be greater than 0 seconds".to_string(),
            ));
        }
        if self.max_quiet_secs > self.max_wall_secs {
            return Err(CoreError::Refused(format!(
                "max_quiet_secs ({}) must not exceed max_wall_secs ({})",
                self.max_quiet_secs, self.max_wall_secs
            )));
        }
        Ok(self)
    }
}

/// Configurable per-size turn clock policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TurnClockPolicy {
    pub easy: TurnClockBudget,
    pub medium: TurnClockBudget,
    pub hard: TurnClockBudget,
}

impl Default for TurnClockPolicy {
    fn default() -> Self {
        Self {
            easy: TurnClockBudget {
                max_wall_secs: EASY_WALL_SECS,
                max_quiet_secs: EASY_QUIET_SECS,
            },
            medium: TurnClockBudget {
                max_wall_secs: MEDIUM_WALL_SECS,
                max_quiet_secs: MEDIUM_QUIET_SECS,
            },
            hard: TurnClockBudget {
                max_wall_secs: HARD_WALL_SECS,
                max_quiet_secs: HARD_QUIET_SECS,
            },
        }
    }
}

impl TurnClockPolicy {
    /// Look up and validate the budget for `size` (`"easy"`, `"medium"`, or `"hard"`,
    /// trimmed ASCII case-insensitively).
    pub fn budget_for_size(&self, size: &str) -> Result<TurnClockBudget, CoreError> {
        let budget = match size.trim().to_ascii_lowercase().as_str() {
            "easy" => self.easy,
            "medium" => self.medium,
            "hard" => self.hard,
            other => {
                return Err(CoreError::Refused(format!(
                    "unknown star size '{other}'; expected easy, medium, or hard"
                )));
            }
        };
        budget.validate()
    }
}

/// Returns the default [`TurnClockBudget`] for `size` (`"easy"`, `"medium"`, or `"hard"`,
/// trimmed ASCII case-insensitively).
pub fn clock_budget_for_size(size: &str) -> Result<TurnClockBudget, CoreError> {
    TurnClockPolicy::default().budget_for_size(size)
}

/// Outcome of evaluating a turn's elapsed and quiet-output durations against its budget.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TurnClockVerdict {
    WithinBudget {
        remaining_wall_secs: u64,
        remaining_quiet_secs: u64,
    },
    QuietTimeout {
        quiet_secs: u64,
        limit_secs: u64,
    },
    WallClockExceeded {
        elapsed_secs: u64,
        limit_secs: u64,
    },
}

/// Evaluate elapsed wall-clock and quiet-output seconds against `budget`.
///
/// Refuses invalid budgets (zero or `max_quiet_secs > max_wall_secs`) and impossible readings
/// (`quiet_secs > elapsed_secs`). Checks the wall-clock limit before the quiet-output limit.
pub fn evaluate_turn_clock(
    budget: TurnClockBudget,
    elapsed_secs: u64,
    quiet_secs: u64,
) -> Result<TurnClockVerdict, CoreError> {
    let valid = budget.validate()?;
    if quiet_secs > elapsed_secs {
        return Err(CoreError::Refused(format!(
            "quiet_secs ({quiet_secs}) cannot exceed elapsed_secs ({elapsed_secs})"
        )));
    }
    if elapsed_secs >= valid.max_wall_secs {
        return Ok(TurnClockVerdict::WallClockExceeded {
            elapsed_secs,
            limit_secs: valid.max_wall_secs,
        });
    }
    if quiet_secs >= valid.max_quiet_secs {
        return Ok(TurnClockVerdict::QuietTimeout {
            quiet_secs,
            limit_secs: valid.max_quiet_secs,
        });
    }
    Ok(TurnClockVerdict::WithinBudget {
        remaining_wall_secs: valid.max_wall_secs - elapsed_secs,
        remaining_quiet_secs: valid.max_quiet_secs - quiet_secs,
    })
}

/// Merge-gate and sky-badge verdict for a round judgment (`docs/work-loop.md` §6 rule 2 & §7 Q7).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnverifiedMergeAssessment {
    pub may_auto_merge: bool,
    /// `"good"`, `"unverified"`, or `"blocked"`.
    pub sky_badge: String,
    pub unverified_checks: Vec<String>,
    pub failing_checks: Vec<String>,
}

/// Assess whether a [`RoundJudgment`] may auto-merge and what sky badge to display.
///
/// - Any fence violation or `CheckValue::NotGood` check -> `blocked`, no auto-merge.
/// - Else any `CheckValue::Unverified` check -> `unverified`, no auto-merge (listing sorted,
///   deduplicated unverified check names).
/// - Else if `judgment.all_good()` -> `good`, auto-merge permitted.
/// - Else (e.g. empty checks or `Passed` without `Good`) -> `blocked`, no auto-merge.
#[must_use]
pub fn assess_unverified_merge_gate(judgment: &RoundJudgment) -> UnverifiedMergeAssessment {
    let mut failing_set = BTreeSet::new();
    let mut unverified_set = BTreeSet::new();

    for check in &judgment.checks {
        match check.status {
            CheckValue::NotGood => {
                failing_set.insert(check.name.clone());
            }
            CheckValue::Unverified => {
                unverified_set.insert(check.name.clone());
            }
            CheckValue::Good | CheckValue::Passed => {}
        }
    }

    let failing_checks: Vec<String> = failing_set.into_iter().collect();
    let unverified_checks: Vec<String> = unverified_set.into_iter().collect();

    if !judgment.fence_violations.is_empty() || !failing_checks.is_empty() {
        return UnverifiedMergeAssessment {
            may_auto_merge: false,
            sky_badge: "blocked".to_string(),
            unverified_checks,
            failing_checks,
        };
    }

    if !unverified_checks.is_empty() {
        return UnverifiedMergeAssessment {
            may_auto_merge: false,
            sky_badge: "unverified".to_string(),
            unverified_checks,
            failing_checks,
        };
    }

    if judgment.all_good() {
        return UnverifiedMergeAssessment {
            may_auto_merge: true,
            sky_badge: "good".to_string(),
            unverified_checks,
            failing_checks,
        };
    }

    UnverifiedMergeAssessment {
        may_auto_merge: false,
        sky_badge: "blocked".to_string(),
        unverified_checks,
        failing_checks,
    }
}
