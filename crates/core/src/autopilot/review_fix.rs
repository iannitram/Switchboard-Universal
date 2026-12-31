//! Pure-Rust `AUTO-3` and `U9`/`U11` fix-size review escalation advisor
//! honouring [`SMALL_FIX_LOC`] (`30` lines) and [`MAX_ROUNDS`] (`2`).

use serde::{Deserialize, Serialize};

use crate::autopilot::review::{step, Outcome, ReviewState, Rung, MAX_ROUNDS, SMALL_FIX_LOC};
use crate::CoreError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FixKind {
    NoFixPass,
    SmallCodeFix,
    DocsOrTestsOnlyFix,
    LargeCodeFix,
    UnfixedFailure,
    NeedsOwnerDecision,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReviewFixVerdict {
    Pass,
    Fixed { loc: u64, docs_or_tests_only: bool },
    Failed,
    NeedsMe,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewAttemptInput {
    pub repo: String,
    pub pr: u64,
    pub expected_head_sha: String,
    pub reviewed_sha: String,
    pub round: usize,
    pub state: ReviewState,
    pub verdict: ReviewFixVerdict,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EscalationDecision {
    ApprovePass,
    CheckFixWithHigherRung {
        fixer_rung: Rung,
        checker_rung: Rung,
        next_round: usize,
        next_state: ReviewState,
    },
    RetryReview {
        next_rung: Rung,
        try_n: u8,
        next_round: usize,
        next_state: ReviewState,
    },
    EscalateWaitingNeedsMe,
    EscalateWaitingAtFable,
    EscalateWaitingMaxRoundsReached,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewFixAdvice {
    pub fix_kind: FixKind,
    pub next_state: ReviewState,
    pub decision: EscalationDecision,
}

#[must_use]
pub fn next_checker_rung(rung: Rung) -> Rung {
    match rung {
        Rung::Easy => Rung::Medium,
        Rung::Medium => Rung::Hard,
        Rung::Hard => Rung::Opus,
        Rung::Opus | Rung::Fable => Rung::Fable,
    }
}

#[must_use]
pub fn rung_name(rung: Rung) -> &'static str {
    match rung {
        Rung::Easy => "easy",
        Rung::Medium => "medium",
        Rung::Hard => "hard",
        Rung::Opus => "opus",
        Rung::Fable => "fable",
    }
}

fn validate_repo(repo: &str) -> Result<(), CoreError> {
    let mut parts = repo.split('/');
    let Some(owner) = parts.next() else {
        return Err(CoreError::Refused("repo must be owner/name".into()));
    };
    let Some(name) = parts.next() else {
        return Err(CoreError::Refused("repo must be owner/name".into()));
    };
    if parts.next().is_some()
        || owner.is_empty()
        || name.is_empty()
        || owner == "."
        || name == "."
        || repo.contains("..")
        || repo.contains('\\')
        || repo.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return Err(CoreError::Refused(format!("invalid repo `{repo}`")));
    }
    Ok(())
}

fn validate_sha(label: &str, sha: &str) -> Result<(), CoreError> {
    if sha.is_empty() || sha.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(CoreError::Refused(format!(
            "`{label}` must be non-empty without whitespace or control characters"
        )));
    }
    Ok(())
}

pub fn evaluate_review_fix_attempt(
    input: &ReviewAttemptInput,
) -> Result<ReviewFixAdvice, CoreError> {
    validate_repo(&input.repo)?;
    if input.pr == 0 {
        return Err(CoreError::Refused("pr number must be >= 1".to_string()));
    }
    validate_sha("expected_head_sha", &input.expected_head_sha)?;
    validate_sha("reviewed_sha", &input.reviewed_sha)?;
    if input.expected_head_sha != input.reviewed_sha {
        return Err(CoreError::Refused(format!(
            "reviewed_sha `{}` does not match expected_head_sha `{}`",
            input.reviewed_sha, input.expected_head_sha
        )));
    }
    if input.round == 0 || input.round > MAX_ROUNDS {
        return Err(CoreError::Refused(format!(
            "review round {} must be within 1..={MAX_ROUNDS}",
            input.round
        )));
    }

    match &input.state {
        ReviewState::Reviewing { rung, try_n } | ReviewState::CheckingFix { rung, try_n } => {
            if *rung == Rung::Fable {
                return Err(CoreError::Refused(
                    "Rung::Fable is Waiting on you (owner-only) and cannot execute automated review".to_string(),
                ));
            }
            if *try_n == 0 || *try_n > 3 {
                return Err(CoreError::Refused(format!(
                    "try_n {} must be within 1..=3",
                    try_n
                )));
            }
        }
        ReviewState::Passed | ReviewState::NeedsMe | ReviewState::AtFable => {
            return Err(CoreError::Refused(
                "cannot evaluate review attempt from an already-terminal ReviewState".to_string(),
            ));
        }
    }

    let (fix_kind, outcome) = match &input.verdict {
        ReviewFixVerdict::Pass => (FixKind::NoFixPass, Outcome::Pass),
        ReviewFixVerdict::Fixed {
            loc,
            docs_or_tests_only,
        } => {
            if *loc == 0 {
                return Err(CoreError::Refused(
                    "Fixed verdict must record loc >= 1".to_string(),
                ));
            }
            let clamped_loc = u32::try_from(*loc).unwrap_or(u32::MAX);
            let kind = if *docs_or_tests_only {
                FixKind::DocsOrTestsOnlyFix
            } else if *loc <= u64::from(SMALL_FIX_LOC) {
                FixKind::SmallCodeFix
            } else {
                FixKind::LargeCodeFix
            };
            (
                kind,
                Outcome::Fixed {
                    loc: clamped_loc,
                    docs_or_tests_only: *docs_or_tests_only,
                },
            )
        }
        ReviewFixVerdict::Failed => (FixKind::UnfixedFailure, Outcome::Failed),
        ReviewFixVerdict::NeedsMe => (FixKind::NeedsOwnerDecision, Outcome::NeedsMe),
    };

    let next_state = step(&input.state, &outcome);

    let decision = match &next_state {
        ReviewState::Passed => EscalationDecision::ApprovePass,
        ReviewState::NeedsMe => EscalationDecision::EscalateWaitingNeedsMe,
        ReviewState::AtFable => EscalationDecision::EscalateWaitingAtFable,
        ReviewState::CheckingFix { rung, .. } => {
            if input.round >= MAX_ROUNDS {
                EscalationDecision::EscalateWaitingMaxRoundsReached
            } else {
                let checker = next_checker_rung(*rung);
                if checker == Rung::Fable {
                    EscalationDecision::EscalateWaitingAtFable
                } else {
                    EscalationDecision::CheckFixWithHigherRung {
                        fixer_rung: *rung,
                        checker_rung: checker,
                        next_round: input.round + 1,
                        next_state: next_state.clone(),
                    }
                }
            }
        }
        ReviewState::Reviewing { rung, try_n } => {
            if input.round >= MAX_ROUNDS {
                EscalationDecision::EscalateWaitingMaxRoundsReached
            } else {
                EscalationDecision::RetryReview {
                    next_rung: *rung,
                    try_n: *try_n,
                    next_round: input.round + 1,
                    next_state: next_state.clone(),
                }
            }
        }
    };

    Ok(ReviewFixAdvice {
        fix_kind,
        next_state,
        decision,
    })
}
