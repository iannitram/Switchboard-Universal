//! Per-star workloop state machine (`docs/work-loop.md` §6 "The loop").
//!
//! Coordinates budget gating (`BudgetGate`), model picking (`TurnRouter`), turn execution
//! (`TurnExecutor`), worktree stall detection (`StallGuard`), three-valued check judging
//! (`CheckRunner`), harness-written handoffs (`HandoffStore`), and persisted caps so an
//! interrupted run resumes at the exact round, tier, and try count.
//!
//! Out of rounds with any check not `Good` (including `Unverified` or bare `Passed`) is **never**
//! reported as ready: the star parks with a `waiting::Item` and a `reports::Report` naming every
//! not-good and unverified check.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::clock::UnixSeconds;
use crate::joblog::JobRow;
use crate::reports::{Changed, Cost, Report};
use crate::waiting::{Item, Source};
use crate::{state_file, CoreError};

use super::handoff::{build_handoff, DiffStat, HandoffInput, HandoffRecord, HandoffStore};
use super::judge::{judge_round, CheckRunner, RoundJudgment};
use super::packet::{
    build_catch_up_packet, extract_code_map_snippet, CatchUpPacket, PacketError, PacketInputs,
};
use super::progress::{ProgressVerdict, StallGuard, MAX_UNCHANGED_TURNS};
use super::StarSpec;

const DEFAULT_TAIL_LIMIT_BYTES: usize = 8192;

/// Caps controlling a star's workloop execution (`docs/work-loop.md` §2 & §6).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkloopCaps {
    pub max_rounds: u32,
    pub tries_per_model: u32,
    pub max_unchanged_turns: u32,
    pub packet_share_pct: u8,
    pub local_only: bool,
}

impl Default for WorkloopCaps {
    fn default() -> Self {
        Self {
            max_rounds: 6,
            tries_per_model: 3,
            max_unchanged_turns: MAX_UNCHANGED_TURNS,
            packet_share_pct: 50,
            local_only: false,
        }
    }
}

/// Budget gate queried before every builder turn (`AUTO-1`).
pub trait BudgetGate {
    fn may_spend(&self, lane: &str) -> Result<bool, CoreError>;
}

/// Model selected by the router for one builder turn.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelPick {
    pub lane: String,
    pub model: String,
    pub window_tokens: usize,
    pub tier: u32,
}

/// Router selecting the pool and model for the current escalation tier.
pub trait TurnRouter {
    fn pick_model(
        &self,
        star: &StarSpec,
        min_tier: u32,
        local_only: bool,
    ) -> Result<Option<ModelPick>, CoreError>;
}

/// Result returned by executing one builder turn in the star's worktree.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TurnResult {
    pub changed_files: Vec<String>,
    pub diff_stat: DiffStat,
    pub before_hash: String,
    pub after_hash: String,
    pub closing_lines: String,
    pub job_row: JobRow,
}

/// Executes one fresh-context builder turn (backed by `FleetBridge` outside `workloop/`).
pub trait TurnExecutor {
    fn execute_turn(
        &self,
        star: &StarSpec,
        pick: &ModelPick,
        packet: &CatchUpPacket,
        round: u32,
    ) -> Result<TurnResult, CoreError>;
}

/// Why a star parked in Waiting on you.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ParkReason {
    Stalled,
    RoundsExhausted,
    EscalationExhausted,
    ReadinessBriefTooLarge,
}

impl ParkReason {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Stalled => "stalled",
            Self::RoundsExhausted => "rounds_exhausted",
            Self::EscalationExhausted => "escalation_exhausted",
            Self::ReadinessBriefTooLarge => "readiness_brief_too_large",
        }
    }
}

/// Terminal or paused outcome of driving a star.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub enum StarOutcome {
    ReadyForPr {
        rounds_used: u32,
        last_model: ModelPick,
        handoff: HandoffRecord,
    },
    WaitingForBudget {
        lane: Option<String>,
        round: u32,
    },
    NeedsSplit {
        round: u32,
        reason: String,
    },
    Parked {
        round: u32,
        reason: ParkReason,
        waiting_item: Item,
        report: Report,
    },
}

/// Persisted per-star loop state enabling cold restarts and budget-pause resumption.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StarRunState {
    pub round: u32,
    pub current_tier: u32,
    pub tries_on_tier: u32,
    pub split_attempted: bool,
    pub last_judgment: Option<RoundJudgment>,
    pub open_unknowns: Vec<String>,
    pub owner_notes: Vec<String>,
    pub completed_outcome: Option<String>,
}

/// Driver coordinating one star's workloop.
pub struct StarDriver<'a> {
    pub store_dir: &'a Path,
    pub caps: &'a WorkloopCaps,
    pub budget: &'a dyn BudgetGate,
    pub router: &'a dyn TurnRouter,
    pub executor: &'a dyn TurnExecutor,
    pub checker: &'a dyn CheckRunner,
    pub code_map_md: &'a str,
    pub now: UnixSeconds,
}

fn safe_star_stem(star_id: &str) -> String {
    star_id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

fn state_path(store_dir: &Path, star_id: &str) -> PathBuf {
    store_dir.join(format!("{}.state.json", safe_star_stem(star_id)))
}

fn stall_path(store_dir: &Path, star_id: &str) -> PathBuf {
    store_dir.join(format!("{}.stall.json", safe_star_stem(star_id)))
}

fn build_parked_artifacts(
    star: &StarSpec,
    reason: ParkReason,
    detail: &str,
    judgment: Option<&RoundJudgment>,
    now: UnixSeconds,
    rows: &[JobRow],
) -> (Item, Report) {
    let mut checked = Vec::new();
    let mut not_checked = Vec::new();
    if let Some(j) = judgment {
        for c in &j.checks {
            let line = format!("{}: {} ({})", c.name, c.status.as_str(), c.reason);
            if c.status == super::judge::CheckValue::Unverified {
                not_checked.push(line);
            } else {
                checked.push(line);
            }
        }
        for v in &j.fence_violations {
            not_checked.push(format!("fence violation: {} ({})", v.path, v.reason));
        }
    } else {
        not_checked.push("no check round completed".to_string());
    }

    let last = rows.last();
    let total_tokens: Option<u64> = {
        let vals: Vec<u64> = rows.iter().filter_map(|r| r.tokens).collect();
        if vals.is_empty() {
            None
        } else {
            Some(vals.into_iter().sum())
        }
    };
    let total_usd: Option<f64> = {
        let vals: Vec<f64> = rows.iter().filter_map(|r| r.cost_usd).collect();
        if vals.is_empty() {
            None
        } else {
            Some(vals.into_iter().sum())
        }
    };
    let total_seconds: Option<f64> = {
        let vals: Vec<f64> = rows.iter().filter_map(|r| r.seconds).collect();
        if vals.is_empty() {
            None
        } else {
            Some(vals.into_iter().sum())
        }
    };

    let report = Report {
        id: star.star_id(),
        title: Some(star.title.clone()),
        project: Some(star.repo.clone()),
        at: Some(now),
        outcome: format!("parked ({})", reason.as_str()),
        failure_mode: Some(detail.to_string()),
        changed: Changed {
            pr: None,
            files: last.and_then(|r| r.files_changed),
            lines: last.and_then(|r| r.loc_changed),
        },
        checked,
        not_checked,
        cost: Cost {
            pool: last.and_then(|r| r.lane.clone()),
            tokens: total_tokens,
            usd: total_usd,
            seconds: total_seconds,
        },
        moves: Vec::new(),
    };

    let waiting_item = Item {
        what: format!("{}: {}", star.star_id(), star.title),
        why: detail.to_string(),
        source: Source::NeedsMe {
            repo: star.repo.clone(),
            number: star.issue,
        },
        link: format!("https://github.com/{}/issues/{}", star.repo, star.issue),
        action: "Open issue".to_string(),
        since: now,
    };

    (waiting_item, report)
}

impl StarDriver<'_> {
    /// Drive `star` until it reaches `ReadyForPr`, pauses for budget, requests a split, or parks.
    pub fn run_star(&self, star: &StarSpec) -> Result<(StarOutcome, Vec<JobRow>), CoreError> {
        let star_id = star.star_id();
        let s_path = state_path(self.store_dir, &star_id);
        let mut state: StarRunState = state_file::load(&s_path)?;
        let stall = StallGuard::new(
            stall_path(self.store_dir, &star_id),
            self.caps.max_unchanged_turns,
        );
        let handoffs = HandoffStore::new(self.store_dir.to_path_buf());
        let code_map_snippet = extract_code_map_snippet(self.code_map_md, &star.code_map_modules);
        let mut rows = Vec::new();

        loop {
            if state.round >= self.caps.max_rounds {
                let detail = rounds_exhausted_detail(state.last_judgment.as_ref());
                state.completed_outcome = Some(ParkReason::RoundsExhausted.as_str().to_string());
                state_file::save(&s_path, &state)?;
                let (waiting_item, report) = build_parked_artifacts(
                    star,
                    ParkReason::RoundsExhausted,
                    &detail,
                    state.last_judgment.as_ref(),
                    self.now,
                    &rows,
                );
                return Ok((
                    StarOutcome::Parked {
                        round: state.round,
                        reason: ParkReason::RoundsExhausted,
                        waiting_item,
                        report,
                    },
                    rows,
                ));
            }

            let pick =
                match self
                    .router
                    .pick_model(star, state.current_tier, self.caps.local_only)?
                {
                    Some(pick) => pick,
                    None => {
                        if self.caps.local_only && !state.split_attempted {
                            state.split_attempted = true;
                            state_file::save(&s_path, &state)?;
                            return Ok((
                                StarOutcome::NeedsSplit {
                                    round: state.round,
                                    reason: "no local model available at requested tier"
                                        .to_string(),
                                },
                                rows,
                            ));
                        }
                        let detail = format!(
                            "escalation exhausted at tier {} after {} rounds",
                            state.current_tier, state.round
                        );
                        state.completed_outcome =
                            Some(ParkReason::EscalationExhausted.as_str().to_string());
                        state_file::save(&s_path, &state)?;
                        let (waiting_item, report) = build_parked_artifacts(
                            star,
                            ParkReason::EscalationExhausted,
                            &detail,
                            state.last_judgment.as_ref(),
                            self.now,
                            &rows,
                        );
                        return Ok((
                            StarOutcome::Parked {
                                round: state.round,
                                reason: ParkReason::EscalationExhausted,
                                waiting_item,
                                report,
                            },
                            rows,
                        ));
                    }
                };

            if !self.budget.may_spend(&pick.lane)? {
                state_file::save(&s_path, &state)?;
                return Ok((
                    StarOutcome::WaitingForBudget {
                        lane: Some(pick.lane),
                        round: state.round,
                    },
                    rows,
                ));
            }

            let last_handoff = handoffs.load(&star_id)?;
            let tries_left = self
                .caps
                .tries_per_model
                .saturating_sub(state.tries_on_tier);
            let packet = match build_catch_up_packet(&PacketInputs {
                star,
                code_map_snippet: &code_map_snippet,
                round: state.round,
                tries_left,
                last_judgment: state.last_judgment.as_ref(),
                last_handoff: last_handoff.as_ref(),
                open_unknowns: &state.open_unknowns,
                owner_notes: &state.owner_notes,
                window_tokens: pick.window_tokens,
                budget_share_pct: self.caps.packet_share_pct,
            }) {
                Ok(pkt) => pkt,
                Err(PacketError::BriefExceedsBudget {
                    brief_bytes,
                    budget_bytes,
                }) => {
                    state.split_attempted = true;
                    state_file::save(&s_path, &state)?;
                    return Ok((
                        StarOutcome::NeedsSplit {
                            round: state.round,
                            reason: format!(
                                "brief ({brief_bytes} bytes) exceeds packet budget ({budget_bytes} bytes)"
                            ),
                        },
                        rows,
                    ));
                }
                Err(PacketError::ZeroWindow) => {
                    return Err(CoreError::Parse("model window is zero tokens".to_string()));
                }
            };

            let turn = self
                .executor
                .execute_turn(star, &pick, &packet, state.round)?;
            rows.push(turn.job_row);

            if let ProgressVerdict::Stalled { streak } =
                stall.record_turn_pair(&turn.before_hash, &turn.after_hash)?
            {
                let detail = format!("worktree unchanged for {streak} consecutive turns");
                state.round += 1;
                state.completed_outcome = Some(ParkReason::Stalled.as_str().to_string());
                state_file::save(&s_path, &state)?;
                let (waiting_item, report) = build_parked_artifacts(
                    star,
                    ParkReason::Stalled,
                    &detail,
                    state.last_judgment.as_ref(),
                    self.now,
                    &rows,
                );
                return Ok((
                    StarOutcome::Parked {
                        round: state.round,
                        reason: ParkReason::Stalled,
                        waiting_item,
                        report,
                    },
                    rows,
                ));
            }

            let judgment = judge_round(
                star,
                &turn.changed_files,
                self.checker,
                DEFAULT_TAIL_LIMIT_BYTES,
            )?;
            let round_number = state.round + 1;
            let handoff = build_handoff(HandoffInput {
                star_id: &star_id,
                round: round_number,
                lane: &pick.lane,
                model: &pick.model,
                files_changed: &turn.changed_files,
                diff_stat: turn.diff_stat,
                judgment: &judgment,
                open_unknowns: &state.open_unknowns,
                model_closing_lines: &turn.closing_lines,
            });
            handoffs.save(&handoff)?;

            state.round = round_number;
            state.tries_on_tier += 1;
            state.last_judgment = Some(judgment.clone());

            if judgment.all_good() {
                state.completed_outcome = Some("ready_for_pr".to_string());
                state_file::save(&s_path, &state)?;
                return Ok((
                    StarOutcome::ReadyForPr {
                        rounds_used: state.round,
                        last_model: pick,
                        handoff,
                    },
                    rows,
                ));
            }

            if state.round >= self.caps.max_rounds {
                let detail = rounds_exhausted_detail(state.last_judgment.as_ref());
                state.completed_outcome = Some(ParkReason::RoundsExhausted.as_str().to_string());
                state_file::save(&s_path, &state)?;
                let (waiting_item, report) = build_parked_artifacts(
                    star,
                    ParkReason::RoundsExhausted,
                    &detail,
                    state.last_judgment.as_ref(),
                    self.now,
                    &rows,
                );
                return Ok((
                    StarOutcome::Parked {
                        round: state.round,
                        reason: ParkReason::RoundsExhausted,
                        waiting_item,
                        report,
                    },
                    rows,
                ));
            }

            if state.tries_on_tier >= self.caps.tries_per_model {
                state.tries_on_tier = 0;
                if self.caps.local_only {
                    state.split_attempted = true;
                    state_file::save(&s_path, &state)?;
                    return Ok((
                        StarOutcome::NeedsSplit {
                            round: state.round,
                            reason: format!(
                                "local_only: {} tries exhausted on {}",
                                self.caps.tries_per_model, pick.model
                            ),
                        },
                        rows,
                    ));
                }
                state.current_tier += 1;
            }

            state_file::save(&s_path, &state)?;
        }
    }
}

fn rounds_exhausted_detail(judgment: Option<&RoundJudgment>) -> String {
    let Some(j) = judgment else {
        return "round cap reached with no completed check judgment".to_string();
    };
    let not_good: Vec<&str> = j.not_good().into_iter().map(|c| c.name.as_str()).collect();
    let unverified = j.unverified_names();
    if unverified.is_empty() {
        format!(
            "round cap reached with not-good checks: {}",
            not_good.join(", ")
        )
    } else {
        format!(
            "round cap reached with not-good checks: {} (unverified: {})",
            not_good.join(", "),
            unverified.join(", ")
        )
    }
}
