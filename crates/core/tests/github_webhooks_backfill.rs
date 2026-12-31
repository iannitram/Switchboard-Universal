use std::collections::BTreeMap;

use switchboard_core::github::snapshot::{Issue, PullRequest, RepoSnapshot};
use switchboard_core::github::webhooks_backfill::{
    reconcile_repo_snapshot, run_backfill_batch, BackfillCursor, RepoReconcileStatus,
};
use switchboard_core::CoreError;

fn snap(repo: &str, read_at: i64) -> RepoSnapshot {
    RepoSnapshot {
        repo: repo.to_string(),
        read_at,
        ..RepoSnapshot::default()
    }
}

fn issue(number: u64, state: &str) -> Issue {
    Issue {
        number,
        title: format!("Issue {number}"),
        state: state.to_string(),
        ..Issue::default()
    }
}

fn pr(number: u64, ci: &str) -> PullRequest {
    PullRequest {
        number,
        title: format!("PR {number}"),
        state: "open".to_string(),
        head_sha: "abc1234".to_string(),
        ci_on_head: ci.to_string(),
        ..PullRequest::default()
    }
}

#[test]
fn heals_missing_and_drifted_snapshots_and_emits_tree_edits() {
    let mut ws = snap("org/alpha", 1_000);
    ws.issues = vec![issue(1, "open")];
    ws.pulls = vec![pr(10, "pending")];

    let mut polled = snap("org/alpha", 1_200);
    polled.issues = vec![issue(1, "closed"), issue(2, "open")];
    polled.pulls = vec![pr(10, "success")];

    let out = reconcile_repo_snapshot(Some(&ws), &polled, false).expect("reconcile");
    assert_eq!(out.status, RepoReconcileStatus::Healed);
    assert!(out.drift.issues_drifted);
    assert!(out.drift.pulls_drifted);
    assert!(out.tree_edit.is_some());

    let missing = reconcile_repo_snapshot(None, &polled, false).expect("missing");
    assert_eq!(missing.status, RepoReconcileStatus::Healed);
    assert!(missing.drift.missing_from_webhooks);
    assert!(missing.tree_edit.is_some());
}

#[test]
fn suppresses_tree_edit_when_semantically_in_sync_despite_element_order() {
    let mut ws = snap("org/alpha", 1_000);
    ws.issues = vec![issue(2, "open"), issue(1, "open")];
    ws.labels = vec!["b".into(), "a".into()];

    let mut polled = snap("org/alpha", 2_000);
    polled.etag = Some("W/\"new\"".into());
    polled.issues = vec![issue(1, "open"), issue(2, "open")];
    polled.labels = vec!["a".into(), "b".into()];

    let out = reconcile_repo_snapshot(Some(&ws), &polled, false).expect("in sync");
    assert_eq!(out.status, RepoReconcileStatus::InSync);
    assert!(!out.drift.has_drift());
    assert!(out.tree_edit.is_none());
}

#[test]
fn prevents_stale_poll_regression_unless_forced() {
    let mut ws = snap("org/alpha", 2_000);
    ws.issues = vec![issue(1, "closed")];

    let mut stale_poll = snap("org/alpha", 1_500);
    stale_poll.issues = vec![issue(1, "open")];

    let skipped = reconcile_repo_snapshot(Some(&ws), &stale_poll, false).unwrap();
    assert_eq!(skipped.status, RepoReconcileStatus::SkippedStalePoll);
    assert_eq!(skipped.snapshot.issues[0].state, "closed");
    assert!(skipped.tree_edit.is_none());

    let forced = reconcile_repo_snapshot(Some(&ws), &stale_poll, true).unwrap();
    assert_eq!(forced.status, RepoReconcileStatus::Healed);
    assert_eq!(forced.snapshot.issues[0].state, "open");
    assert!(forced.tree_edit.is_some());
}

#[test]
fn batch_runs_on_startup_skips_before_nightly_and_runs_after_nightly() {
    let mut existing = BTreeMap::new();
    existing.insert("org/alpha".to_string(), snap("org/alpha", 1_000));

    let mut drifted = snap("org/alpha", 1_100);
    drifted.archived = true;
    let clean = snap("org/beta", 1_100);
    existing.insert("org/beta".to_string(), clean.clone());

    // Startup: cursor is None -> runs immediately.
    let r1 = run_backfill_batch(
        &BackfillCursor::default(),
        &existing,
        &[clean.clone(), drifted.clone()],
        3_600,
        3,
        false,
    )
    .unwrap();
    assert!(r1.ran);
    assert_eq!(r1.next_cursor.last_backfill_at, Some(3_600));
    assert_eq!(r1.tree_edits.len(), 1); // only org/alpha drifted

    // 1 hour later (02:00 UTC, before 03:00 UTC nightly boundary): skipped.
    let r2 = run_backfill_batch(
        &r1.next_cursor,
        &existing,
        &[drifted.clone()],
        7_200,
        3,
        false,
    )
    .unwrap();
    assert!(!r2.ran);
    assert!(r2.tree_edits.is_empty());

    // At 03:00 UTC (10_800): due again!
    let r3 = run_backfill_batch(&r1.next_cursor, &existing, &[drifted], 10_800, 3, false).unwrap();
    assert!(r3.ran);
    assert_eq!(r3.next_cursor.last_backfill_at, Some(10_800));
}

#[test]
fn refuses_mismatched_invalid_or_duplicate_repos_and_bad_clock() {
    let ws = snap("org/alpha", 100);
    let other = snap("org/beta", 200);
    assert!(matches!(
        reconcile_repo_snapshot(Some(&ws), &other, false),
        Err(CoreError::Refused(_))
    ));

    let traversal = snap("../escape", 200);
    assert!(matches!(
        reconcile_repo_snapshot(None, &traversal, false),
        Err(CoreError::Refused(_))
    ));

    assert!(matches!(
        run_backfill_batch(
            &BackfillCursor::default(),
            &BTreeMap::new(),
            &[ws.clone(), ws],
            1_000,
            3,
            false
        ),
        Err(CoreError::Refused(_))
    ));

    assert!(matches!(
        run_backfill_batch(
            &BackfillCursor::default(),
            &BTreeMap::new(),
            &[],
            1_000,
            24,
            false
        ),
        Err(CoreError::Refused(_))
    ));
}

#[test]
fn carbon_skips_partial_poll_over_full_snapshot_and_refuses_duplicate_ids() {
    let mut full_ws = snap("org/alpha", 1_000);
    full_ws.issues = vec![issue(1, "open"), issue(2, "open")];

    let mut partial_poll = snap("org/alpha", 1_500);
    partial_poll.issues = vec![issue(1, "open")];
    partial_poll.partial = vec!["issues".to_string()];

    let skipped = reconcile_repo_snapshot(Some(&full_ws), &partial_poll, false).unwrap();
    assert_eq!(skipped.status, RepoReconcileStatus::SkippedPartialPoll);
    assert_eq!(skipped.snapshot.issues.len(), 2);
    assert!(skipped.tree_edit.is_none());

    let mut dup_issues = snap("org/alpha", 1_600);
    dup_issues.issues = vec![issue(7, "open"), issue(7, "closed")];
    assert!(matches!(
        reconcile_repo_snapshot(None, &dup_issues, false),
        Err(CoreError::Refused(_))
    ));

    let case_a = snap("Org/Alpha", 1_000);
    let case_b = snap("org/alpha", 1_100);
    assert!(matches!(
        run_backfill_batch(
            &BackfillCursor::default(),
            &BTreeMap::new(),
            &[case_a, case_b],
            1_200,
            3,
            false
        ),
        Err(CoreError::Refused(_))
    ));
}
