use switchboard_core::reports::{Changed, Cost, Filter, Move, Report};
use switchboard_core::reports_rollup::{is_report_unverified, rollup_reports};
use switchboard_core::CoreError;

fn sample_move() -> Move {
    Move {
        from_service: "local".to_string(),
        from_model: "qwen".to_string(),
        to_service: "cloud".to_string(),
        to_model: "sonnet".to_string(),
        why: "escalation".to_string(),
    }
}

#[allow(clippy::too_many_arguments)]
fn sample_report(
    id: &str,
    project: Option<&str>,
    outcome: &str,
    failure_mode: Option<&str>,
    pool: Option<&str>,
    tokens: Option<u64>,
    usd: Option<f64>,
    seconds: Option<f64>,
) -> Report {
    let changed = Changed::default();
    Report {
        id: id.to_string(),
        title: Some(format!("Report {id}")),
        project: project.map(str::to_string),
        at: Some(1_735_600_000),
        outcome: outcome.to_string(),
        failure_mode: failure_mode.map(str::to_string),
        changed,
        checked: vec!["cargo test".to_string()],
        not_checked: Vec::new(),
        cost: Cost {
            pool: pool.map(str::to_string),
            tokens,
            usd,
            seconds,
        },
        moves: Vec::new(),
    }
}

#[test]
fn empty_reports_produce_zero_rollup() {
    let rollup = rollup_reports(&[], None).expect("empty rollup should succeed");
    assert_eq!(rollup.total_reports, 0);
    assert_eq!(rollup.total_tokens, 0);
    assert_eq!(rollup.total_usd, 0.0);
    assert_eq!(rollup.total_seconds, 0.0);
    assert_eq!(rollup.total_moves, 0);
    assert!(rollup.unverified_report_ids.is_empty());
    assert!(rollup.by_pool.is_empty());
    assert!(rollup.by_project.is_empty());
}

#[test]
fn unverified_detection_covers_not_checked_outcome_and_checked_text() {
    let mut r1 = sample_report(
        "r1",
        Some("org/alpha"),
        "pass",
        None,
        None,
        None,
        None,
        None,
    );
    assert!(!is_report_unverified(&r1));

    r1.not_checked.push("ui check".to_string());
    assert!(is_report_unverified(&r1));

    let r2 = sample_report(
        "r2",
        Some("org/alpha"),
        "UNVERIFIED",
        None,
        None,
        None,
        None,
        None,
    );
    assert!(is_report_unverified(&r2));

    let mut r3 = sample_report(
        "r3",
        Some("org/alpha"),
        "done",
        None,
        None,
        None,
        None,
        None,
    );
    r3.checked = vec!["clippy: Unverified locally".to_string()];
    assert!(is_report_unverified(&r3));
}

#[test]
fn groups_by_pool_and_project_with_unassigned_fallback_and_moves() {
    let mut r1 = sample_report(
        "job-1",
        Some("org/alpha"),
        "merged",
        None,
        Some("local"),
        Some(1_200),
        Some(0.111_111_4),
        Some(12.345_678_4),
    );
    r1.not_checked.push("browser".to_string());
    r1.moves = vec![sample_move(), sample_move()];

    let r2 = sample_report(
        "job-2",
        Some("org/alpha"),
        "pass",
        Some("timeout"),
        Some("local"),
        Some(800),
        Some(0.222_222_4),
        Some(7.654_321_4),
    );

    let r3 = sample_report(
        "job-3",
        Some("   "),
        "failed",
        None,
        None,
        Some(u64::MAX - 5),
        Some(1.5),
        Some(30.0),
    );

    let rollup = rollup_reports(&[r1, r2, r3], None).expect("rollup should succeed");
    assert_eq!(rollup.total_reports, 3);
    assert_eq!(rollup.total_tokens, u64::MAX);
    assert_eq!(rollup.total_usd, 1.833_334);
    assert_eq!(rollup.total_seconds, 50.0);
    assert_eq!(rollup.total_moves, 2);
    assert_eq!(rollup.unverified_report_ids, vec!["job-1".to_string()]);

    let local = rollup.by_pool.get("local").expect("local pool present");
    assert_eq!(local.report_count, 2);
    assert_eq!(local.tokens, 2_000);
    assert_eq!(local.usd, 0.333_334);
    assert_eq!(local.seconds, 20.0);

    let unassigned_pool = rollup
        .by_pool
        .get("unassigned")
        .expect("unassigned pool present");
    assert_eq!(unassigned_pool.report_count, 1);

    let alpha = rollup
        .by_project
        .get("org/alpha")
        .expect("org/alpha project present");
    assert_eq!(alpha.total, 2);
    assert_eq!(alpha.passed, 1);
    assert_eq!(alpha.failed, 1);
    assert_eq!(alpha.unverified_reports, 1);
    assert_eq!(alpha.total_moves, 2);

    let unassigned_project = rollup
        .by_project
        .get("unassigned")
        .expect("unassigned project present");
    assert_eq!(unassigned_project.failed, 1);
}

#[test]
fn applies_filter_before_validating_and_rolling_up() {
    let good = sample_report(
        "good-1",
        Some("org/alpha"),
        "passed",
        None,
        Some("cloud"),
        Some(500),
        Some(0.25),
        Some(5.0),
    );
    let excluded_other_project = sample_report(
        "bad-other",
        Some("org/beta"),
        "failed",
        Some("crash"),
        Some("cloud"),
        Some(100),
        Some(-5.0),
        Some(1.0),
    );
    let filter = Filter {
        project: Some("org/alpha".to_string()),
        outcome: Some("passed".to_string()),
        pool: Some("cloud".to_string()),
    };

    let rollup = rollup_reports(&[good, excluded_other_project], Some(&filter))
        .expect("filtered rollup should ignore excluded project");
    assert_eq!(rollup.total_reports, 1);
    assert_eq!(rollup.total_tokens, 500);
    assert_eq!(rollup.total_usd, 0.25);
}

#[test]
fn refuses_invalid_ids_and_non_finite_or_negative_costs() {
    let empty_id = sample_report("", Some("org/alpha"), "pass", None, None, None, None, None);
    assert!(matches!(
        rollup_reports(&[empty_id], None),
        Err(CoreError::Refused(_))
    ));

    let ctrl_id = sample_report(
        "bad\nid",
        Some("org/alpha"),
        "pass",
        None,
        None,
        None,
        None,
        None,
    );
    assert!(matches!(
        rollup_reports(&[ctrl_id], None),
        Err(CoreError::Refused(_))
    ));

    let neg_usd = sample_report(
        "r-neg-usd",
        Some("org/alpha"),
        "pass",
        None,
        None,
        None,
        Some(-0.01),
        None,
    );
    assert!(matches!(
        rollup_reports(&[neg_usd], None),
        Err(CoreError::Refused(_))
    ));

    let nan_sec = sample_report(
        "r-nan-sec",
        Some("org/alpha"),
        "pass",
        None,
        None,
        None,
        None,
        Some(f64::NAN),
    );
    assert!(matches!(
        rollup_reports(&[nan_sec], None),
        Err(CoreError::Refused(_))
    ));

    let inf_usd = sample_report(
        "r-inf-usd",
        Some("org/alpha"),
        "pass",
        None,
        None,
        None,
        Some(f64::INFINITY),
        None,
    );
    assert!(matches!(
        rollup_reports(&[inf_usd], None),
        Err(CoreError::Refused(_))
    ));
}

#[test]
fn carbon_regression_no_checks_negative_zero_and_duplicate_id() {
    let mut r = sample_report(
        "r-nochecks",
        Some("org/alpha"),
        "done",
        None,
        Some("local"),
        Some(10),
        Some(-0.0),
        Some(-0.0),
    );
    r.checked = vec![switchboard_core::reports::NO_CHECKS.to_string()];
    assert!(is_report_unverified(&r));

    let rollup = rollup_reports(std::slice::from_ref(&r), None).expect("rollup ok");
    assert!(!rollup.total_usd.is_sign_negative());
    assert!(!rollup.total_seconds.is_sign_negative());
    assert_eq!(
        rollup.unverified_report_ids.len(),
        rollup
            .by_project
            .values()
            .map(|p| p.unverified_reports)
            .sum::<usize>()
    );

    let dup = vec![r.clone(), r];
    assert!(matches!(
        rollup_reports(&dup, None),
        Err(CoreError::Refused(_))
    ));
}
