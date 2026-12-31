use std::collections::BTreeMap;

use switchboard_core::gamification_ledger::{
    epoch_seconds_to_utc_day, evaluate_projected_quests, project_snapshot_closures,
};
use switchboard_core::github::snapshot::{Issue, PullRequest, RepoSnapshot, ReviewVerdict};
use switchboard_core::joblog::JobRow;
use switchboard_core::CoreError;

fn base_snapshot(repo: &str, read_at: i64) -> RepoSnapshot {
    RepoSnapshot {
        repo: repo.to_string(),
        read_at,
        ..RepoSnapshot::default()
    }
}

fn closed_issue(number: u64, closed_by_pr: Option<u64>) -> Issue {
    Issue {
        number,
        title: format!("Issue {number}"),
        state: "closed".to_string(),
        closed_by_pr,
        ..Issue::default()
    }
}

fn merged_pr(number: u64, closes: Vec<u64>, verdicts: Vec<ReviewVerdict>) -> PullRequest {
    PullRequest {
        number,
        title: format!("PR {number}"),
        state: "merged".to_string(),
        head_sha: format!("sha{number}"),
        head_ref: format!("feat/{number}"),
        closes,
        verdicts,
        ci_on_head: "success".to_string(),
        ..PullRequest::default()
    }
}

fn pass_verdict(sha: &str) -> ReviewVerdict {
    ReviewVerdict {
        verdict: "PASS".to_string(),
        sha: sha.to_string(),
        needs_me: false,
    }
}

fn fail_verdict(sha: &str) -> ReviewVerdict {
    ReviewVerdict {
        verdict: "FAIL".to_string(),
        sha: sha.to_string(),
        needs_me: false,
    }
}

#[test]
fn epoch_seconds_to_utc_day_handles_epoch_leap_and_year_end() {
    assert_eq!(epoch_seconds_to_utc_day(0).unwrap(), "1970-01-01");
    assert_eq!(
        epoch_seconds_to_utc_day(1_709_210_096).unwrap(),
        "2024-02-29"
    );
    assert_eq!(
        epoch_seconds_to_utc_day(1_798_761_599).unwrap(),
        "2026-12-31"
    );
}

#[test]
fn epoch_seconds_to_utc_day_refuses_negative_and_year_over_9999() {
    assert!(matches!(
        epoch_seconds_to_utc_day(-1),
        Err(CoreError::Refused(_))
    ));
    assert!(matches!(
        epoch_seconds_to_utc_day(253_402_300_800),
        Err(CoreError::Refused(_))
    ));
}

#[test]
fn project_filters_only_merged_pr_closures_and_prefers_closed_by_pr() {
    let mut snap = base_snapshot("org/alpha", 1_798_700_000);
    snap.issues = vec![
        closed_issue(0, Some(10)),
        closed_issue(1, Some(12)),
        closed_issue(2, None),
        closed_issue(3, None),
        closed_issue(5, Some(16)),
    ];
    let mut pr12 = merged_pr(12, vec![], vec![pass_verdict("sha12")]);
    pr12.labels.push("fixed-in-review".to_string());
    let mut unmerged_pr16 = merged_pr(16, vec![5], vec![pass_verdict("sha16")]);
    unmerged_pr16.state = "closed".to_string();

    snap.pulls = vec![
        merged_pr(11, vec![1], vec![pass_verdict("sha11")]),
        pr12,
        merged_pr(20, vec![2], vec![fail_verdict("sha20")]),
        merged_pr(14, vec![2], vec![pass_verdict("sha14")]),
        unmerged_pr16,
    ];

    let events = project_snapshot_closures(&[snap], &[], &BTreeMap::new()).unwrap();
    assert_eq!(events.len(), 2);
    assert_eq!(events[0].issue, 1);
    assert!(!events[0].first_pass_review);
    assert_eq!(events[1].issue, 2);
    assert!(events[1].first_pass_review);
}

#[test]
fn project_used_local_qwen_excludes_implicit_fallback_and_failed_rows() {
    let mut snap = base_snapshot("org/alpha", 1_798_700_000);
    snap.issues = vec![
        closed_issue(1, Some(101)),
        closed_issue(2, Some(102)),
        closed_issue(3, Some(103)),
        closed_issue(4, Some(104)),
    ];
    snap.pulls = vec![
        merged_pr(101, vec![1], vec![pass_verdict("s1")]),
        merged_pr(102, vec![2], vec![pass_verdict("s2")]),
        merged_pr(103, vec![3], vec![pass_verdict("s3")]),
        merged_pr(104, vec![4], vec![pass_verdict("s4")]),
    ];

    let rows = vec![
        JobRow {
            id: Some("org/alpha#1:build".to_string()),
            lane: Some("Qwen".to_string()),
            outcome: Some("pass".to_string()),
            ..JobRow::default()
        },
        JobRow {
            id: Some("org/alpha#102".to_string()),
            model: Some("local/qwen3-coder".to_string()),
            outcome: Some("ok".to_string()),
            ..JobRow::default()
        },
        JobRow {
            id: Some("org/alpha#3".to_string()),
            lane: Some("qwen".to_string()),
            implicit: true,
            ..JobRow::default()
        },
        JobRow {
            id: Some("org/alpha#3/retry".to_string()),
            lane: Some("qwen".to_string()),
            fallback: Some("gemini braked".to_string()),
            ..JobRow::default()
        },
        JobRow {
            id: Some("org/alpha#4".to_string()),
            lane: Some("qwen".to_string()),
            outcome: Some("fail".to_string()),
            ..JobRow::default()
        },
    ];

    let events = project_snapshot_closures(&[snap], &rows, &BTreeMap::new()).unwrap();
    let by_issue: BTreeMap<u64, _> = events.into_iter().map(|e| (e.issue, e)).collect();

    assert!(by_issue[&1].used_local_qwen);
    assert!(by_issue[&2].used_local_qwen);
    assert!(!by_issue[&3].used_local_qwen);
    assert!(!by_issue[&4].used_local_qwen);
}

#[test]
fn evaluates_projected_quests_streaks_and_badges_end_to_end() {
    let mut snap = base_snapshot("org/alpha", 1_798_761_000); // 2026-12-31
    snap.issues = vec![
        closed_issue(1, Some(11)),
        closed_issue(2, Some(12)),
        closed_issue(3, Some(13)),
    ];
    snap.pulls = vec![
        merged_pr(11, vec![1], vec![pass_verdict("s1")]),
        merged_pr(12, vec![2], vec![pass_verdict("s2")]),
        merged_pr(13, vec![3], vec![pass_verdict("s3")]),
    ];

    let mut overrides = BTreeMap::new();
    overrides.insert(("org/alpha".to_string(), 1), 1_798_588_200); // 2026-12-29
    overrides.insert(("org/alpha".to_string(), 2), 1_798_674_600); // 2026-12-30
    overrides.insert(("org/alpha".to_string(), 3), 1_798_761_000); // 2026-12-31

    let summary = evaluate_projected_quests(&[snap], &[], &overrides, "2026-12-31").unwrap();
    assert_eq!(summary.total_stars_lit, 3);
    assert_eq!(summary.first_pass_stars, 3);
    assert_eq!(summary.current_streak_days, 3);
    assert_eq!(summary.longest_streak_days, 3);
    assert!(summary.badges.iter().any(|b| b.id == "clean-orbit"));
    assert!(summary
        .badges
        .iter()
        .any(|b| b.id == "constellation-streak"));
}

#[test]
fn refuses_negative_timestamps_and_malformed_repo_slugs() {
    let bad_ts = base_snapshot("org/alpha", -10);
    assert!(matches!(
        project_snapshot_closures(&[bad_ts], &[], &BTreeMap::new()),
        Err(CoreError::Refused(_))
    ));

    for bad_repo in [
        "",
        "org",
        "org/",
        "/repo",
        "org/..",
        "org/./a",
        "org\\repo",
        "org/a b",
    ] {
        let snap = base_snapshot(bad_repo, 100);
        assert!(matches!(
            project_snapshot_closures(&[snap], &[], &BTreeMap::new()),
            Err(CoreError::Refused(_))
        ));
    }
}

#[test]
fn carbon_handles_i64_max_and_rejects_incomplete_or_error_qwen_outcomes() {
    assert!(matches!(
        epoch_seconds_to_utc_day(i64::MAX),
        Err(CoreError::Refused(_))
    ));

    let mut snap = base_snapshot("org/alpha", 1_798_700_000);
    snap.issues = vec![closed_issue(1, Some(11)), closed_issue(2, Some(12))];
    snap.pulls = vec![
        merged_pr(11, vec![1], vec![pass_verdict("s1")]),
        merged_pr(12, vec![2], vec![pass_verdict("s2")]),
    ];

    let rows = vec![
        JobRow {
            id: Some("org/alpha#1:build".to_string()),
            lane: Some("qwen".to_string()),
            outcome: None,
            ..JobRow::default()
        },
        JobRow {
            id: Some("org/alpha#2:build".to_string()),
            lane: Some("qwen".to_string()),
            outcome: Some("timeout".to_string()),
            ..JobRow::default()
        },
    ];
    let events = project_snapshot_closures(&[snap], &rows, &BTreeMap::new()).unwrap();
    assert!(!events[0].used_local_qwen);
    assert!(events[0].first_pass_review);
    assert!(!events[1].used_local_qwen);
    assert!(!events[1].first_pass_review);
}
