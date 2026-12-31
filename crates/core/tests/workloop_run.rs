#![allow(clippy::type_complexity)]
use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use switchboard_core::joblog::JobRow;
use switchboard_core::workloop::handoff::DiffStat;
use switchboard_core::workloop::judge::{CheckExecution, CheckRunner, CheckValue};
use switchboard_core::workloop::packet::CatchUpPacket;
use switchboard_core::workloop::run::{
    BudgetGate, ModelPick, ParkReason, StarDriver, StarOutcome, TurnExecutor, TurnResult,
    TurnRouter, WorkloopCaps,
};
use switchboard_core::workloop::{LockedCheck, StarSpec};
use switchboard_core::CoreError;

static COUNTER: AtomicU64 = AtomicU64::new(1);

fn temp_dir(label: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "sb-workloop-run-{label}-{}-{n}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn star_with_checks(checks: &[&str]) -> StarSpec {
    StarSpec {
        repo: "org/app".to_string(),
        issue: 12,
        node_id: None,
        title: "Workloop run test".to_string(),
        size: "S".to_string(),
        brief: "Implement feature.".to_string(),
        files_allowed: vec!["crates/core/src/workloop/**".to_string()],
        locked_test_files: vec!["crates/core/tests/locked.rs".to_string()],
        code_map_modules: vec!["crates/core/src/workloop".to_string()],
        checks: checks
            .iter()
            .map(|name| LockedCheck {
                name: (*name).to_string(),
                command: format!("check {name}"),
                required_for_good: true,
            })
            .collect(),
    }
}

struct FixedBudget(bool);
impl BudgetGate for FixedBudget {
    fn may_spend(&self, _lane: &str) -> Result<bool, CoreError> {
        Ok(self.0)
    }
}

struct TierRouter;
impl TurnRouter for TierRouter {
    fn pick_model(
        &self,
        _star: &StarSpec,
        min_tier: u32,
        local_only: bool,
    ) -> Result<Option<ModelPick>, CoreError> {
        if local_only && min_tier > 0 {
            return Ok(None);
        }
        Ok(Some(ModelPick {
            lane: if min_tier == 0 { "local" } else { "cloud" }.to_string(),
            model: format!("model-t{min_tier}"),
            window_tokens: 4000,
            tier: min_tier,
        }))
    }
}

struct ScriptedExecutor {
    prompts: RefCell<Vec<String>>,
    tiers: RefCell<Vec<u32>>,
    stall: bool,
}

impl TurnExecutor for ScriptedExecutor {
    fn execute_turn(
        &self,
        _star: &StarSpec,
        pick: &ModelPick,
        packet: &CatchUpPacket,
        round: u32,
    ) -> Result<TurnResult, CoreError> {
        self.prompts.borrow_mut().push(packet.prompt.clone());
        self.tiers.borrow_mut().push(pick.tier);
        let (before_hash, after_hash) = if self.stall {
            ("same".to_string(), "same".to_string())
        } else {
            (format!("h{round}"), format!("h{}", round + 1))
        };
        Ok(TurnResult {
            changed_files: vec!["crates/core/src/workloop/mod.rs".to_string()],
            diff_stat: DiffStat {
                files_changed: 1,
                insertions: 5,
                deletions: 1,
            },
            before_hash,
            after_hash,
            closing_lines: format!("Round {round} done."),
            job_row: JobRow {
                lane: Some(pick.lane.clone()),
                model: Some(pick.model.clone()),
                tokens: Some(100),
                cost_usd: Some(0.01),
                seconds: Some(1.5),
                ..JobRow::default()
            },
        })
    }
}

struct ScriptedChecker {
    fn_status: Box<dyn Fn(usize, &str) -> CheckValue>,
    calls: RefCell<usize>,
    total_checks: usize,
}

impl CheckRunner for ScriptedChecker {
    fn run_check(
        &self,
        _star: &StarSpec,
        check: &LockedCheck,
    ) -> Result<CheckExecution, CoreError> {
        let mut calls = self.calls.borrow_mut();
        let round = *calls / self.total_checks;
        *calls += 1;
        let status = (self.fn_status)(round, &check.name);
        Ok(CheckExecution {
            status,
            exit_code: if status == CheckValue::NotGood { 1 } else { 0 },
            reason: format!("{status:?} on round {round}"),
            output: if status == CheckValue::NotGood {
                format!("failure tail for {}", check.name)
            } else {
                String::new()
            },
        })
    }
}

#[test]
fn happy_path_passes_handoff_and_reaches_ready_for_pr() {
    let dir = temp_dir("happy");
    let caps = WorkloopCaps::default();
    let exec = ScriptedExecutor {
        prompts: RefCell::new(Vec::new()),
        tiers: RefCell::new(Vec::new()),
        stall: false,
    };
    let checker = ScriptedChecker {
        fn_status: Box::new(|round, name| {
            if round == 0 && name == "tests" {
                CheckValue::NotGood
            } else {
                CheckValue::Good
            }
        }),
        calls: RefCell::new(0),
        total_checks: 2,
    };
    let driver = StarDriver {
        store_dir: &dir,
        caps: &caps,
        budget: &FixedBudget(true),
        router: &TierRouter,
        executor: &exec,
        checker: &checker,
        code_map_md: "",
        now: 1_700_000_000,
    };

    let (outcome, rows) = driver
        .run_star(&star_with_checks(&["build", "tests"]))
        .unwrap();
    assert!(matches!(
        outcome,
        StarOutcome::ReadyForPr { rounds_used: 2, .. }
    ));
    assert_eq!(rows.len(), 2);
    let prompts = exec.prompts.borrow();
    assert!(prompts[1].contains("failure tail for tests"));
    assert!(prompts[1].contains("Star: org/app#12 | Round: 1"));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn rounds_exhausted_with_unverified_check_never_reports_ready() {
    let dir = temp_dir("rounds");
    let caps = WorkloopCaps::default();
    let exec = ScriptedExecutor {
        prompts: RefCell::new(Vec::new()),
        tiers: RefCell::new(Vec::new()),
        stall: false,
    };
    let checker = ScriptedChecker {
        fn_status: Box::new(|_round, name| {
            if name == "c5" {
                CheckValue::Unverified
            } else {
                CheckValue::Good
            }
        }),
        calls: RefCell::new(0),
        total_checks: 5,
    };
    let driver = StarDriver {
        store_dir: &dir,
        caps: &caps,
        budget: &FixedBudget(true),
        router: &TierRouter,
        executor: &exec,
        checker: &checker,
        code_map_md: "",
        now: 1_700_000_000,
    };

    let (outcome, rows) = driver
        .run_star(&star_with_checks(&["c1", "c2", "c3", "c4", "c5"]))
        .unwrap();
    assert_eq!(rows.len(), 6);
    match outcome {
        StarOutcome::Parked {
            round: 6,
            reason: ParkReason::RoundsExhausted,
            waiting_item,
            report,
        } => {
            assert!(waiting_item.why.contains("c5"));
            assert!(report.not_checked.iter().any(|l| l.contains("c5")));
        }
        other => panic!("expected RoundsExhausted park, got {other:?}"),
    }

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn stall_guard_parks_on_second_unchanged_turn() {
    let dir = temp_dir("stall");
    let caps = WorkloopCaps::default();
    let exec = ScriptedExecutor {
        prompts: RefCell::new(Vec::new()),
        tiers: RefCell::new(Vec::new()),
        stall: true,
    };
    let checker = ScriptedChecker {
        fn_status: Box::new(|_, _| CheckValue::NotGood),
        calls: RefCell::new(0),
        total_checks: 1,
    };
    let driver = StarDriver {
        store_dir: &dir,
        caps: &caps,
        budget: &FixedBudget(true),
        router: &TierRouter,
        executor: &exec,
        checker: &checker,
        code_map_md: "",
        now: 1_700_000_000,
    };

    let (outcome, rows) = driver.run_star(&star_with_checks(&["build"])).unwrap();
    assert_eq!(rows.len(), 2);
    assert!(matches!(
        outcome,
        StarOutcome::Parked {
            round: 2,
            reason: ParkReason::Stalled,
            ..
        }
    ));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn escalates_tier_after_three_tries_or_requests_split_when_local_only() {
    let dir = temp_dir("escalate");
    let exec = ScriptedExecutor {
        prompts: RefCell::new(Vec::new()),
        tiers: RefCell::new(Vec::new()),
        stall: false,
    };
    let checker = ScriptedChecker {
        fn_status: Box::new(|round, _| {
            if round >= 3 {
                CheckValue::Good
            } else {
                CheckValue::NotGood
            }
        }),
        calls: RefCell::new(0),
        total_checks: 1,
    };
    let driver = StarDriver {
        store_dir: &dir,
        caps: &WorkloopCaps::default(),
        budget: &FixedBudget(true),
        router: &TierRouter,
        executor: &exec,
        checker: &checker,
        code_map_md: "",
        now: 1_700_000_000,
    };

    let (outcome, _) = driver.run_star(&star_with_checks(&["build"])).unwrap();
    assert!(matches!(
        outcome,
        StarOutcome::ReadyForPr { rounds_used: 4, .. }
    ));
    assert_eq!(*exec.tiers.borrow(), vec![0, 0, 0, 1]);

    let local_dir = temp_dir("local_only");
    let local_caps = WorkloopCaps {
        local_only: true,
        ..WorkloopCaps::default()
    };
    let local_exec = ScriptedExecutor {
        prompts: RefCell::new(Vec::new()),
        tiers: RefCell::new(Vec::new()),
        stall: false,
    };
    let local_checker = ScriptedChecker {
        fn_status: Box::new(|_, _| CheckValue::NotGood),
        calls: RefCell::new(0),
        total_checks: 1,
    };
    let local_driver = StarDriver {
        store_dir: &local_dir,
        caps: &local_caps,
        budget: &FixedBudget(true),
        router: &TierRouter,
        executor: &local_exec,
        checker: &local_checker,
        code_map_md: "",
        now: 1_700_000_000,
    };
    let (local_outcome, _) = local_driver
        .run_star(&star_with_checks(&["build"]))
        .unwrap();
    assert!(matches!(
        local_outcome,
        StarOutcome::NeedsSplit { round: 3, .. }
    ));

    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&local_dir);
}

#[test]
fn budget_gate_pauses_and_resumes_from_disk() {
    let dir = temp_dir("budget");
    let caps = WorkloopCaps::default();
    let star = star_with_checks(&["build"]);

    let paused_driver = StarDriver {
        store_dir: &dir,
        caps: &caps,
        budget: &FixedBudget(false),
        router: &TierRouter,
        executor: &ScriptedExecutor {
            prompts: RefCell::new(Vec::new()),
            tiers: RefCell::new(Vec::new()),
            stall: false,
        },
        checker: &ScriptedChecker {
            fn_status: Box::new(|_, _| CheckValue::Good),
            calls: RefCell::new(0),
            total_checks: 1,
        },
        code_map_md: "",
        now: 1_700_000_000,
    };
    let (paused, rows) = paused_driver.run_star(&star).unwrap();
    assert!(rows.is_empty());
    assert!(matches!(
        paused,
        StarOutcome::WaitingForBudget { round: 0, .. }
    ));

    let resumed_driver = StarDriver {
        store_dir: &dir,
        caps: &caps,
        budget: &FixedBudget(true),
        router: &TierRouter,
        executor: &ScriptedExecutor {
            prompts: RefCell::new(Vec::new()),
            tiers: RefCell::new(Vec::new()),
            stall: false,
        },
        checker: &ScriptedChecker {
            fn_status: Box::new(|_, _| CheckValue::Good),
            calls: RefCell::new(0),
            total_checks: 1,
        },
        code_map_md: "",
        now: 1_700_000_100,
    };
    let (resumed, rows) = resumed_driver.run_star(&star).unwrap();
    assert_eq!(rows.len(), 1);
    assert!(matches!(
        resumed,
        StarOutcome::ReadyForPr { rounds_used: 1, .. }
    ));

    let _ = std::fs::remove_dir_all(&dir);
}
