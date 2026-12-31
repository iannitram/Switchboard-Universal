use serde_json::json;
use switchboard_core::github::webhooks_apply::apply_webhook_payload;
use switchboard_core::github::{RepoSnapshot, ReviewVerdict};
use switchboard_core::CoreError;

fn empty_snapshot() -> RepoSnapshot {
    RepoSnapshot {
        repo: "org/alpha".to_string(),
        read_at: 1_000,
        etag: None,
        archived: false,
        issues: Vec::new(),
        pulls: Vec::new(),
        milestones: Vec::new(),
        labels: Vec::new(),
        roadmap_md: None,
        code_map_md: None,
        partial: Vec::new(),
    }
}

#[test]
fn issue_open_close_upsert_and_idempotent_replay() {
    let mut snap = empty_snapshot();
    let open_payload = json!({
        "repository": { "full_name": "org/alpha" },
        "issue": {
            "number": 42,
            "title": "Add webhook apply",
            "state": "OPEN",
            "labels": [{ "name": "feature: webhooks" }, "priority: high"],
            "milestone": { "title": "Train 11" },
            "body": "Incremental updates."
        }
    });

    let out = apply_webhook_payload(&mut snap, "issues", &open_payload, 1_100)
        .expect("issue open should succeed");
    assert!(out.changed);
    assert!(out.tree_edit.is_some());
    assert_eq!(snap.read_at, 1_100);
    assert_eq!(snap.issues.len(), 1);
    assert_eq!(snap.issues[0].number, 42);
    assert_eq!(snap.issues[0].state, "open");
    assert_eq!(snap.issues[0].milestone.as_deref(), Some("Train 11"));

    let replay = apply_webhook_payload(&mut snap, "issues", &open_payload, 1_200)
        .expect("replay should succeed");
    assert!(!replay.changed);
    assert!(replay.tree_edit.is_none());
    assert_eq!(snap.read_at, 1_100);

    let close_payload = json!({
        "repository": { "full_name": "org/alpha" },
        "issue": {
            "number": 42,
            "title": "Add webhook apply",
            "state": "closed",
            "labels": [{ "name": "feature: webhooks" }],
            "milestone": { "title": "Train 11" },
            "body": "Incremental updates."
        }
    });
    let closed = apply_webhook_payload(&mut snap, "issues", &close_payload, 1_300)
        .expect("issue close should succeed");
    assert!(closed.changed);
    assert!(closed.tree_edit.is_some());
    assert_eq!(snap.issues[0].state, "closed");
    assert_eq!(snap.read_at, 1_300);
}

#[test]
fn pull_request_head_sha_change_resets_ci_and_extracts_closes() {
    let mut snap = empty_snapshot();
    let pr_open = json!({
        "repository": { "full_name": "org/alpha" },
        "pull_request": {
            "number": 7,
            "title": "Implement webhooks",
            "state": "open",
            "merged": false,
            "draft": false,
            "head": { "sha": "aaa111", "ref": "feat/webhooks" },
            "labels": [{ "name": "ready" }],
            "body": "Closes #42\nfixes   #9\nencloses #99\nResolves #42"
        }
    });

    let out1 = apply_webhook_payload(&mut snap, "pull_request", &pr_open, 1_050)
        .expect("pr open should apply");
    assert!(out1.changed);
    assert_eq!(snap.pulls[0].closes, vec![9, 42]);
    assert_eq!(snap.pulls[0].ci_on_head, "pending");

    let suite_ok = json!({
        "repository": { "full_name": "org/alpha" },
        "check_suite": {
            "head_sha": "aaa111",
            "status": "completed",
            "conclusion": "success"
        }
    });
    let ci_ok = apply_webhook_payload(&mut snap, "check_suite", &suite_ok, 1_080)
        .expect("check_suite should apply");
    assert!(ci_ok.changed);
    assert_eq!(snap.pulls[0].ci_on_head, "success");

    snap.pulls[0].verdicts.push(ReviewVerdict {
        verdict: "PASS".to_string(),
        sha: "aaa111".to_string(),
        needs_me: false,
    });

    let pr_sync = json!({
        "repository": { "full_name": "org/alpha" },
        "pull_request": {
            "number": 7,
            "title": "Implement webhooks",
            "state": "open",
            "merged": false,
            "draft": false,
            "head": { "sha": "bbb222", "ref": "feat/webhooks" },
            "labels": [{ "name": "ready" }],
            "body": "Closes #42"
        }
    });
    let out2 = apply_webhook_payload(&mut snap, "pull_request", &pr_sync, 1_120)
        .expect("pr sync should apply");
    assert!(out2.changed);
    assert_eq!(snap.pulls[0].head_sha, "bbb222");
    assert_eq!(snap.pulls[0].ci_on_head, "pending");
    assert_eq!(snap.pulls[0].verdicts.len(), 1);

    let suite_fail = json!({
        "repository": { "full_name": "org/alpha" },
        "check_suite": {
            "head_sha": "bbb222",
            "status": "completed",
            "conclusion": "failure"
        }
    });
    let ci_fail = apply_webhook_payload(&mut snap, "check_suite", &suite_fail, 1_150)
        .expect("check_suite failure should apply");
    assert!(ci_fail.changed);
    assert_eq!(snap.pulls[0].ci_on_head, "failure");
}

#[test]
fn repository_archived_toggle_and_ignored_event() {
    let mut snap = empty_snapshot();
    let archive_payload = json!({
        "action": "archived",
        "repository": { "full_name": "org/alpha", "archived": true }
    });
    let out = apply_webhook_payload(&mut snap, "repository", &archive_payload, 2_000)
        .expect("archive event should apply");
    assert!(out.changed);
    assert!(snap.archived);
    assert!(out.tree_edit.is_some());

    let ignored = apply_webhook_payload(
        &mut snap,
        "star",
        &json!({ "repository": { "full_name": "org/alpha" } }),
        2_100,
    )
    .expect("ignored event should succeed");
    assert!(!ignored.changed);
    assert!(ignored.tree_edit.is_none());
    assert_eq!(snap.read_at, 2_000);
}

#[test]
fn cross_repo_and_missing_repo_payloads_refused() {
    let mut snap = empty_snapshot();
    let wrong_repo = json!({
        "repository": { "full_name": "org/beta" },
        "issue": { "number": 1, "title": "Spoof", "state": "open" }
    });
    let err = apply_webhook_payload(&mut snap, "issues", &wrong_repo, 1_000)
        .expect_err("wrong repo must be refused");
    assert!(matches!(err, CoreError::Refused(_)));

    let missing_repo = json!({
        "issue": { "number": 1, "title": "No repo", "state": "open" }
    });
    let err = apply_webhook_payload(&mut snap, "issues", &missing_repo, 1_000)
        .expect_err("missing repo must be refused");
    assert!(matches!(err, CoreError::Refused(_)));
}

#[test]
fn carbon_regression_dot_repo_close_variants_and_merged_pr_closes_issue() {
    let mut bad_snap = empty_snapshot();
    bad_snap.repo = "org/..".to_string();
    assert!(matches!(
        apply_webhook_payload(
            &mut bad_snap,
            "repository",
            &json!({ "repository": { "full_name": "org/.." } }),
            1_000
        ),
        Err(CoreError::Refused(_))
    ));

    let mut snap = empty_snapshot();
    apply_webhook_payload(
        &mut snap,
        "issues",
        &json!({
            "repository": { "full_name": "org/alpha" },
            "issue": { "number": 7, "title": "Bug", "state": "open" }
        }),
        1_010,
    )
    .expect("open issue #7");

    let pr_merged = json!({
        "repository": { "full_name": "org/alpha" },
        "pull_request": {
            "number": 15,
            "title": "Fix bug",
            "state": "closed",
            "merged": true,
            "draft": false,
            "head": { "sha": "ccc333", "ref": "fix/7" },
            "labels": [],
            "body": "Fix #7\nClosed: #8\nResolves: #9"
        }
    });
    let out = apply_webhook_payload(&mut snap, "pull_request", &pr_merged, 1_050)
        .expect("merged PR should apply");
    assert!(out.changed);
    assert_eq!(snap.pulls[0].closes, vec![7, 8, 9]);
    assert_eq!(snap.issues[0].state, "closed");
    assert_eq!(snap.issues[0].closed_by_pr, Some(15));
}
