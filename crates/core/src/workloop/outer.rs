//! Outer backlog loop and deterministic replay bench for `workloop` (`docs/work-loop.md` §6).

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

use serde::{Deserialize, Serialize};

use super::backlog::{next_per_repo, plan_backlog, ReadinessGap};
use super::handoff::DiffStat;
use super::judge::{CheckExecution, CheckRunner, CheckValue};
use super::packet::CatchUpPacket;
use super::run::{
    BudgetGate, ModelPick, StarDriver, StarOutcome, TurnExecutor, TurnResult, TurnRouter,
    WorkloopCaps,
};
use super::{LockedCheck, StarSpec};
use crate::github::Issue;
use crate::joblog::JobRow;
use crate::CoreError;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BacklogRunReport {
    pub outcomes: Vec<(String, StarOutcome)>,
    pub blocked: Vec<(String, Vec<u64>)>,
    pub not_ready: Vec<(String, Vec<ReadinessGap>)>,
    pub total_rows: usize,
}

pub fn run_outer_backlog(
    driver: &StarDriver<'_>,
    stars: &[StarSpec],
    issues: &[Issue],
    extra_edges: &[(u64, u64)],
) -> Result<BacklogRunReport, CoreError> {
    let mut remaining_stars = stars.to_vec();
    let mut working_issues = issues.to_vec();
    let mut outcomes = Vec::new();
    let mut total_rows = 0usize;
    let empty_active = BTreeSet::new();

    loop {
        let plan = plan_backlog(
            &remaining_stars,
            &working_issues,
            extra_edges,
            &empty_active,
        );
        let picked = next_per_repo(&plan);
        if picked.is_empty() {
            return Ok(BacklogRunReport {
                outcomes,
                blocked: plan.blocked,
                not_ready: plan.not_ready,
                total_rows,
            });
        }

        for star in picked {
            let (outcome, rows) = driver.run_star(&star)?;
            total_rows += rows.len();
            let star_id = star.star_id();
            let issue_num = star.issue;
            let is_ready = matches!(outcome, StarOutcome::ReadyForPr { .. });
            let is_waiting_budget = matches!(outcome, StarOutcome::WaitingForBudget { .. });

            outcomes.push((star_id, outcome));
            remaining_stars.retain(|s| !(s.repo == star.repo && s.issue == issue_num));

            if is_ready {
                let shared_across_repos = stars
                    .iter()
                    .any(|s| s.issue == issue_num && s.repo != star.repo);
                if !shared_across_repos {
                    if let Some(issue) = working_issues.iter_mut().find(|i| i.number == issue_num) {
                        issue.state = "closed".to_string();
                    }
                }
            }

            if is_waiting_budget {
                let updated = plan_backlog(
                    &remaining_stars,
                    &working_issues,
                    extra_edges,
                    &empty_active,
                );
                return Ok(BacklogRunReport {
                    outcomes,
                    blocked: updated.blocked,
                    not_ready: updated.not_ready,
                    total_rows,
                });
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReplayCheckScript {
    pub name: String,
    pub status: CheckValue,
    pub exit_code: i32,
    pub reason: String,
    pub output: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReplayTurnScript {
    pub changed_files: Vec<String>,
    pub insertions: usize,
    pub deletions: usize,
    pub worktree_moved: bool,
    pub closing_lines: String,
    pub checks: Vec<ReplayCheckScript>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReplayFixture {
    pub name: String,
    pub star: StarSpec,
    pub caps: WorkloopCaps,
    pub window_tokens: usize,
    pub turns: Vec<ReplayTurnScript>,
    pub expected_outcome: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplayCaseResult {
    pub name: String,
    pub actual_outcome: String,
    pub expected_outcome: String,
    pub passed: bool,
    pub rounds_run: usize,
}

pub fn classify_outcome_tag(outcome: &StarOutcome) -> String {
    match outcome {
        StarOutcome::ReadyForPr { .. } => "ready_for_pr".to_string(),
        StarOutcome::WaitingForBudget { .. } => "waiting_for_budget".to_string(),
        StarOutcome::NeedsSplit { .. } => "needs_split".to_string(),
        StarOutcome::Parked { reason, .. } => format!("parked:{}", reason.as_str()),
    }
}

struct AlwaysOpenBudget;

impl BudgetGate for AlwaysOpenBudget {
    fn may_spend(&self, _lane: &str) -> Result<bool, CoreError> {
        Ok(true)
    }
}

struct ReplayRouter {
    window_tokens: usize,
}

impl TurnRouter for ReplayRouter {
    fn pick_model(
        &self,
        _star: &StarSpec,
        min_tier: u32,
        local_only: bool,
    ) -> Result<Option<ModelPick>, CoreError> {
        if min_tier == 0 {
            Ok(Some(ModelPick {
                lane: "local".to_string(),
                model: "replay-local".to_string(),
                window_tokens: self.window_tokens,
                tier: 0,
            }))
        } else if local_only {
            Ok(None)
        } else {
            Ok(Some(ModelPick {
                lane: "cloud".to_string(),
                model: format!("replay-cloud-{min_tier}"),
                window_tokens: self.window_tokens,
                tier: min_tier,
            }))
        }
    }
}

struct ReplayExecutor<'a> {
    turns: &'a [ReplayTurnScript],
    cursor: AtomicUsize,
    hash_epoch: AtomicUsize,
}

impl TurnExecutor for ReplayExecutor<'_> {
    fn execute_turn(
        &self,
        _star: &StarSpec,
        pick: &ModelPick,
        _packet: &CatchUpPacket,
        _round: u32,
    ) -> Result<TurnResult, CoreError> {
        let idx = self.cursor.fetch_add(1, Ordering::SeqCst);
        let script = self
            .turns
            .get(idx)
            .or_else(|| self.turns.last())
            .ok_or_else(|| CoreError::Refused("replay fixture has no turn scripts".to_string()))?;

        let prev_epoch = self.hash_epoch.load(Ordering::SeqCst);
        let next_epoch = if script.worktree_moved {
            self.hash_epoch.fetch_add(1, Ordering::SeqCst) + 1
        } else {
            prev_epoch
        };

        Ok(TurnResult {
            changed_files: script.changed_files.clone(),
            diff_stat: DiffStat {
                files_changed: script.changed_files.len(),
                insertions: script.insertions,
                deletions: script.deletions,
            },
            before_hash: format!("tree-{prev_epoch}"),
            after_hash: format!("tree-{next_epoch}"),
            closing_lines: script.closing_lines.clone(),
            job_row: JobRow {
                lane: Some(pick.lane.clone()),
                model: Some(pick.model.clone()),
                tokens: Some(0),
                cost_usd: Some(0.0),
                seconds: Some(0.01),
                ..JobRow::default()
            },
        })
    }
}

struct ReplayCheckRunner<'a> {
    turns: &'a [ReplayTurnScript],
    executor: &'a ReplayExecutor<'a>,
}

impl CheckRunner for ReplayCheckRunner<'_> {
    fn run_check(
        &self,
        _star: &StarSpec,
        check: &LockedCheck,
    ) -> Result<CheckExecution, CoreError> {
        let done = self.executor.cursor.load(Ordering::SeqCst);
        let idx = done.saturating_sub(1);
        let turn = self.turns.get(idx).or_else(|| self.turns.last());
        if let Some(script) = turn {
            if let Some(c) = script.checks.iter().find(|entry| entry.name == check.name) {
                return Ok(CheckExecution {
                    status: c.status,
                    exit_code: c.exit_code,
                    reason: c.reason.clone(),
                    output: c.output.clone(),
                });
            }
        }
        Ok(CheckExecution {
            status: CheckValue::Unverified,
            exit_code: 1,
            reason: "check not scripted in replay turn".to_string(),
            output: String::new(),
        })
    }
}

pub fn run_replay_bench(
    fixtures: &[ReplayFixture],
    scratch_dir: &Path,
) -> Result<Vec<ReplayCaseResult>, CoreError> {
    let mut results = Vec::with_capacity(fixtures.len());

    for (idx, fixture) in fixtures.iter().enumerate() {
        let safe_name: String = fixture
            .name
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let case_dir = scratch_dir.join(format!("{idx}-{safe_name}"));
        let _ = std::fs::remove_dir_all(&case_dir);
        std::fs::create_dir_all(&case_dir)
            .map_err(|e| CoreError::Io(format!("create replay dir {}: {e}", case_dir.display())))?;

        let budget = AlwaysOpenBudget;
        let router = ReplayRouter {
            window_tokens: fixture.window_tokens,
        };
        let executor = ReplayExecutor {
            turns: &fixture.turns,
            cursor: AtomicUsize::new(0),
            hash_epoch: AtomicUsize::new(0),
        };
        let checker = ReplayCheckRunner {
            turns: &fixture.turns,
            executor: &executor,
        };

        let driver = StarDriver {
            store_dir: &case_dir,
            caps: &fixture.caps,
            budget: &budget,
            router: &router,
            executor: &executor,
            checker: &checker,
            code_map_md: "",
            now: 1_700_000_000,
        };

        let (outcome, _rows) = driver.run_star(&fixture.star)?;
        let actual_outcome = classify_outcome_tag(&outcome);
        let passed = actual_outcome == fixture.expected_outcome;
        let rounds_run = executor.cursor.load(Ordering::SeqCst);

        results.push(ReplayCaseResult {
            name: fixture.name.clone(),
            actual_outcome,
            expected_outcome: fixture.expected_outcome.clone(),
            passed,
            rounds_run,
        });
    }

    Ok(results)
}
