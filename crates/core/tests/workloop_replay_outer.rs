use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Mutex;

use switchboard_core::github::Issue;
use switchboard_core::joblog::JobRow;
use switchboard_core::workloop::handoff::DiffStat;
use switchboard_core::workloop::judge::{CheckExecution, CheckRunner, CheckValue};
use switchboard_core::workloop::outer::{
    classify_outcome_tag, run_outer_backlog, run_replay_bench, ReplayCheckScript, ReplayFixture,
    ReplayTurnScript,
};
use switchboard_core::workloop::packet::CatchUpPacket;
use switchboard_core::workloop::run::{
    BudgetGate, ModelPick, ParkReason, StarDriver, StarOutcome, TurnExecutor, TurnResult,
    TurnRouter, WorkloopCaps,
};
use switchboard_core::workloop::{LockedCheck, StarSpec};
use switchboard_core::CoreError;

fn make_star(repo: &str, issue: u64, title: &str) -> StarSpec {
    StarSpec {
        repo: repo.to_string(),
        issue,
        node_id: Some(format!("node-{issue}")),
        title: title.to_string(),
        size: "easy".to_string(),
        brief: format!("Implement {title} cleanly within allowed files."),
        files_allowed: vec![format!("src/star_{issue}.rs")],
        locked_test_files: vec![format!("tests/star_{issue}.rs")],
        code_map_modules: vec!["workloop".to_string()],
        checks: vec![LockedCheck {
            name: "test".to_string(),
            command: "cargo test".to_string(),
            required_for_good: true,
        }],
    }
}

fn make_issue(number: u64, title: &str, body: &str) -> Issue {
    Issue {
        number,
        title: title.to_string(),
        state: "open".to_string(),
        labels: vec!["ready".to_string()],
        milestone: None,
        body: body.to_string(),
        closed_by_pr: None,
    }
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("switchboard-outer-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

struct ControlledBudget {
    open_after: Mutex<Option<usize>>,
    calls: Mutex<usize>,
}

impl BudgetGate for ControlledBudget {
    fn may_spend(&self, _lane: &str) -> Result<bool, CoreError> {
        let mut calls = self.calls.lock().expect("lock calls");
        *calls += 1;
        if let Some(limit) = *self.open_after.lock().expect("lock limit") {
            return Ok(*calls <= limit);
        }
        Ok(true)
    }
}

struct FixedRouter;

impl TurnRouter for FixedRouter {
    fn pick_model(
        &self,
        _star: &StarSpec,
        min_tier: u32,
        _local_only: bool,
    ) -> Result<Option<ModelPick>, CoreError> {
        if min_tier > 0 {
            return Ok(None);
        }
        Ok(Some(ModelPick {
            lane: "local".to_string(),
            model: "local-test".to_string(),
            window_tokens: 32_000,
            tier: 0,
        }))
    }
}

struct ScriptedExecutor {
    park_issues: Vec<u64>,
    counts: Mutex<BTreeMap<u64, usize>>,
}

impl TurnExecutor for ScriptedExecutor {
    fn execute_turn(
        &self,
        star: &StarSpec,
        pick: &ModelPick,
        _packet: &CatchUpPacket,
        _round: u32,
    ) -> Result<TurnResult, CoreError> {
        let mut counts = self.counts.lock().expect("lock counts");
        let entry = counts.entry(star.issue).or_insert(0);
        let prev = *entry;
        *entry += 1;
        let moved = !self.park_issues.contains(&star.issue);
        Ok(TurnResult {
            changed_files: star.files_allowed.clone(),
            diff_stat: DiffStat {
                files_changed: usize::from(moved),
                insertions: if moved { 5 } else { 0 },
                deletions: 0,
            },
            before_hash: format!("h-{}-{prev}", star.issue),
            after_hash: if moved {
                format!("h-{}-{}", star.issue, *entry)
            } else {
                format!("h-{}-{prev}", star.issue)
            },
            closing_lines: "done".to_string(),
            job_row: JobRow {
                lane: Some(pick.lane.clone()),
                model: Some(pick.model.clone()),
                tokens: Some(100),
                cost_usd: Some(0.0),
                seconds: Some(0.1),
                ..JobRow::default()
            },
        })
    }
}

struct AlwaysGoodChecks;

impl CheckRunner for AlwaysGoodChecks {
    fn run_check(
        &self,
        _star: &StarSpec,
        _check: &LockedCheck,
    ) -> Result<CheckExecution, CoreError> {
        Ok(CheckExecution {
            status: CheckValue::Good,
            exit_code: 0,
            reason: "ok".to_string(),
            output: "pass".to_string(),
        })
    }
}

#[test]
fn outer_backlog_unblocks_chain_a_b_c() {
    let stars = vec![
        make_star("org/app", 1, "Star A"),
        make_star("org/app", 2, "Star B"),
        make_star("org/app", 3, "Star C"),
    ];
    let issues = vec![
        make_issue(1, "Star A", "Spec A"),
        make_issue(2, "Star B", "Blocked by #1"),
        make_issue(3, "Star C", "Blocked by #2"),
    ];
    let edges = vec![];

    let budget = ControlledBudget {
        open_after: Mutex::new(None),
        calls: Mutex::new(0),
    };
    let router = FixedRouter;
    let executor = ScriptedExecutor {
        park_issues: vec![],
        counts: Mutex::new(BTreeMap::new()),
    };
    let checker = AlwaysGoodChecks;
    let caps = WorkloopCaps::default();
    let dir = temp_dir("chain");

    let driver = StarDriver {
        store_dir: &dir,
        caps: &caps,
        budget: &budget,
        router: &router,
        executor: &executor,
        checker: &checker,
        code_map_md: "",
        now: 1_700_000_000,
    };

    let report = run_outer_backlog(&driver, &stars, &issues, &edges).expect("outer run succeeds");
    assert_eq!(report.outcomes.len(), 3);
    assert_eq!(report.outcomes[0].0, "org/app#1");
    assert_eq!(report.outcomes[1].0, "org/app#2");
    assert_eq!(report.outcomes[2].0, "org/app#3");
    assert!(report
        .outcomes
        .iter()
        .all(|(_, o)| matches!(o, StarOutcome::ReadyForPr { .. })));
    assert!(report.blocked.is_empty());
    assert!(report.total_rows >= 3);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn outer_backlog_stops_on_waiting_for_budget() {
    let stars = vec![
        make_star("org/app", 1, "Star A"),
        make_star("org/app", 2, "Star B"),
    ];
    let issues = vec![
        make_issue(1, "Star A", "Spec A"),
        make_issue(2, "Star B", "Spec B"),
    ];

    let budget = ControlledBudget {
        open_after: Mutex::new(Some(0)),
        calls: Mutex::new(0),
    };
    let router = FixedRouter;
    let executor = ScriptedExecutor {
        park_issues: vec![],
        counts: Mutex::new(BTreeMap::new()),
    };
    let checker = AlwaysGoodChecks;
    let caps = WorkloopCaps::default();
    let dir = temp_dir("budget");

    let driver = StarDriver {
        store_dir: &dir,
        caps: &caps,
        budget: &budget,
        router: &router,
        executor: &executor,
        checker: &checker,
        code_map_md: "",
        now: 1_700_000_000,
    };

    let report = run_outer_backlog(&driver, &stars, &issues, &[]).expect("budget stop succeeds");
    assert_eq!(report.outcomes.len(), 1);
    assert_eq!(
        classify_outcome_tag(&report.outcomes[0].1),
        "waiting_for_budget"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn replay_bench_verifies_happy_stall_rounds_and_needs_split() {
    let caps = WorkloopCaps {
        max_rounds: 2,
        max_unchanged_turns: 1,
        local_only: true,
        ..WorkloopCaps::default()
    };

    let mut oversized_star = make_star("org/app", 13, "Oversized");
    oversized_star.brief = "brief content ".repeat(500);

    let fixtures = vec![
        ReplayFixture {
            name: "happy-path".to_string(),
            star: make_star("org/app", 10, "Happy"),
            caps: caps.clone(),
            window_tokens: 32_000,
            turns: vec![ReplayTurnScript {
                changed_files: vec!["src/star_10.rs".to_string()],
                insertions: 12,
                deletions: 2,
                worktree_moved: true,
                closing_lines: "all green".to_string(),
                checks: vec![ReplayCheckScript {
                    name: "test".to_string(),
                    status: CheckValue::Good,
                    exit_code: 0,
                    reason: "ok".to_string(),
                    output: "passed".to_string(),
                }],
            }],
            expected_outcome: "ready_for_pr".to_string(),
        },
        ReplayFixture {
            name: "stall-parked".to_string(),
            star: make_star("org/app", 11, "Stall"),
            caps: caps.clone(),
            window_tokens: 32_000,
            turns: vec![ReplayTurnScript {
                changed_files: vec![],
                insertions: 0,
                deletions: 0,
                worktree_moved: false,
                closing_lines: "no progress".to_string(),
                checks: vec![ReplayCheckScript {
                    name: "test".to_string(),
                    status: CheckValue::NotGood,
                    exit_code: 1,
                    reason: "failed".to_string(),
                    output: "err".to_string(),
                }],
            }],
            expected_outcome: format!("parked:{}", ParkReason::Stalled.as_str()),
        },
        ReplayFixture {
            name: "rounds-exhausted".to_string(),
            star: make_star("org/app", 12, "Unverified"),
            caps: caps.clone(),
            window_tokens: 32_000,
            turns: vec![
                ReplayTurnScript {
                    changed_files: vec!["src/star_12.rs".to_string()],
                    insertions: 4,
                    deletions: 1,
                    worktree_moved: true,
                    closing_lines: "still unverified".to_string(),
                    checks: vec![ReplayCheckScript {
                        name: "test".to_string(),
                        status: CheckValue::Unverified,
                        exit_code: 1,
                        reason: "timeout".to_string(),
                        output: String::new(),
                    }],
                },
                ReplayTurnScript {
                    changed_files: vec!["src/star_12.rs".to_string()],
                    insertions: 2,
                    deletions: 0,
                    worktree_moved: true,
                    closing_lines: "still unverified 2".to_string(),
                    checks: vec![ReplayCheckScript {
                        name: "test".to_string(),
                        status: CheckValue::Unverified,
                        exit_code: 1,
                        reason: "timeout".to_string(),
                        output: String::new(),
                    }],
                },
            ],
            expected_outcome: format!("parked:{}", ParkReason::RoundsExhausted.as_str()),
        },
        ReplayFixture {
            name: "needs-split".to_string(),
            star: oversized_star,
            caps,
            window_tokens: 256,
            turns: vec![],
            expected_outcome: "needs_split".to_string(),
        },
    ];

    let dir = temp_dir("replay");
    let results = run_replay_bench(&fixtures, &dir).expect("replay bench executes");
    assert_eq!(results.len(), 4);
    for result in &results {
        assert!(
            result.passed,
            "fixture '{}' expected '{}' got '{}'",
            result.name, result.expected_outcome, result.actual_outcome
        );
    }

    let _ = std::fs::remove_dir_all(&dir);
}
