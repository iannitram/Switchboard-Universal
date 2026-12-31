use switchboard_core::workloop::{
    assess_unverified_merge_gate, clock_budget_for_size, evaluate_turn_clock, CheckOutcome,
    CheckValue, FenceViolation, RoundJudgment, TurnClockBudget, TurnClockPolicy, TurnClockVerdict,
    EASY_QUIET_SECS, EASY_WALL_SECS, HARD_QUIET_SECS, HARD_WALL_SECS, MEDIUM_QUIET_SECS,
    MEDIUM_WALL_SECS,
};
use switchboard_core::CoreError;

fn check(name: &str, status: CheckValue) -> CheckOutcome {
    CheckOutcome {
        name: name.to_string(),
        status,
        exit_code: if matches!(status, CheckValue::NotGood) {
            1
        } else {
            0
        },
        reason: "test".to_string(),
        output_tail: String::new(),
    }
}

#[test]
fn default_budgets_match_per_size_constants() {
    let easy = clock_budget_for_size("easy").unwrap();
    assert_eq!(easy.max_wall_secs, EASY_WALL_SECS);
    assert_eq!(easy.max_quiet_secs, EASY_QUIET_SECS);

    let medium = clock_budget_for_size("  Medium ").unwrap();
    assert_eq!(medium.max_wall_secs, MEDIUM_WALL_SECS);
    assert_eq!(medium.max_quiet_secs, MEDIUM_QUIET_SECS);

    let hard = clock_budget_for_size("HARD").unwrap();
    assert_eq!(hard.max_wall_secs, HARD_WALL_SECS);
    assert_eq!(hard.max_quiet_secs, HARD_QUIET_SECS);
}

#[test]
fn rejects_unknown_sizes_and_invalid_custom_budgets() {
    assert!(matches!(
        clock_budget_for_size("huge"),
        Err(CoreError::Refused(_))
    ));
    let bad_zero = TurnClockPolicy {
        easy: TurnClockBudget {
            max_wall_secs: 0,
            max_quiet_secs: 0,
        },
        ..TurnClockPolicy::default()
    };
    assert!(matches!(
        bad_zero.budget_for_size("easy"),
        Err(CoreError::Refused(_))
    ));
    let bad_order = TurnClockPolicy {
        medium: TurnClockBudget {
            max_wall_secs: 100,
            max_quiet_secs: 120,
        },
        ..TurnClockPolicy::default()
    };
    assert!(matches!(
        bad_order.budget_for_size("medium"),
        Err(CoreError::Refused(_))
    ));
}

#[test]
fn evaluate_turn_clock_within_budget_reports_remaining() {
    let budget = clock_budget_for_size("easy").unwrap();
    let verdict = evaluate_turn_clock(budget, 400, 120).unwrap();
    assert_eq!(
        verdict,
        TurnClockVerdict::WithinBudget {
            remaining_wall_secs: 800,
            remaining_quiet_secs: 180,
        }
    );
}

#[test]
fn evaluate_turn_clock_prefers_wall_clock_over_quiet_timeout() {
    let budget = clock_budget_for_size("easy").unwrap();
    let verdict = evaluate_turn_clock(budget, 1_200, 350).unwrap();
    assert_eq!(
        verdict,
        TurnClockVerdict::WallClockExceeded {
            elapsed_secs: 1_200,
            limit_secs: 1_200,
        }
    );
}

#[test]
fn evaluate_turn_clock_detects_quiet_timeout_and_rejects_impossible_quiet() {
    let budget = clock_budget_for_size("medium").unwrap();
    let verdict = evaluate_turn_clock(budget, 1_000, 720).unwrap();
    assert_eq!(
        verdict,
        TurnClockVerdict::QuietTimeout {
            quiet_secs: 720,
            limit_secs: 720,
        }
    );
    assert!(matches!(
        evaluate_turn_clock(budget, 100, 150),
        Err(CoreError::Refused(_))
    ));
}

#[test]
fn merge_gate_allows_auto_merge_only_when_all_good() {
    let judgment = RoundJudgment {
        checks: vec![
            check("cargo test", CheckValue::Good),
            check("clippy", CheckValue::Good),
        ],
        fence_violations: Vec::new(),
    };
    let assessment = assess_unverified_merge_gate(&judgment);
    assert!(assessment.may_auto_merge);
    assert_eq!(assessment.sky_badge, "good");
    assert!(assessment.unverified_checks.is_empty());
    assert!(assessment.failing_checks.is_empty());
}

#[test]
fn merge_gate_marks_unverified_and_deduplicates_sorted_names() {
    let judgment = RoundJudgment {
        checks: vec![
            check("screenshot", CheckValue::Unverified),
            check("cargo test", CheckValue::Good),
            check("mechanics", CheckValue::Unverified),
            check("screenshot", CheckValue::Unverified),
        ],
        fence_violations: Vec::new(),
    };
    let assessment = assess_unverified_merge_gate(&judgment);
    assert!(!assessment.may_auto_merge);
    assert_eq!(assessment.sky_badge, "unverified");
    assert_eq!(
        assessment.unverified_checks,
        vec!["mechanics".to_string(), "screenshot".to_string()]
    );
    assert!(assessment.failing_checks.is_empty());
}

#[test]
fn merge_gate_blocks_on_not_good_or_fence_violation_or_empty_checks() {
    let failing = RoundJudgment {
        checks: vec![
            check("screenshot", CheckValue::Unverified),
            check("cargo test", CheckValue::NotGood),
        ],
        fence_violations: Vec::new(),
    };
    let a1 = assess_unverified_merge_gate(&failing);
    assert!(!a1.may_auto_merge);
    assert_eq!(a1.sky_badge, "blocked");
    assert_eq!(a1.failing_checks, vec!["cargo test".to_string()]);
    assert_eq!(a1.unverified_checks, vec!["screenshot".to_string()]);

    let fenced = RoundJudgment {
        checks: vec![check("cargo test", CheckValue::Good)],
        fence_violations: vec![FenceViolation {
            path: "outside.rs".to_string(),
            reason: "outside files_allowed".to_string(),
        }],
    };
    let a2 = assess_unverified_merge_gate(&fenced);
    assert!(!a2.may_auto_merge);
    assert_eq!(a2.sky_badge, "blocked");

    let empty = RoundJudgment {
        checks: Vec::new(),
        fence_violations: Vec::new(),
    };
    let a3 = assess_unverified_merge_gate(&empty);
    assert!(!a3.may_auto_merge);
    assert_eq!(a3.sky_badge, "blocked");
}
