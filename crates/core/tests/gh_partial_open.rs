//! GH-1: open-only partial warnings for issues and PRs.

use serde_json::{json, Value};
use switchboard_core::github::poll::{parse_repo, REPO_QUERY};

const T0: i64 = 1_800_000_000;
fn partial(repo: Value) -> Vec<String> {
    parse_repo("o/a", &json!({ "repository": repo }), T0)
        .unwrap()
        .partial
}
fn node(n: u64, state: &str) -> Value {
    json!({ "number": n, "title": "t", "state": state })
}

#[test]
fn issues_are_partial_only_when_an_open_issue_was_left_out() {
    let nodes = json!([node(1, "OPEN"), node(2, "OPEN"), node(3, "CLOSED")]);
    assert!(partial(json!({ "openIssueCount": { "totalCount": 2 }, "issues": { "nodes": nodes, "pageInfo": { "hasNextPage": true } } })).is_empty());
    assert_eq!(
        partial(
            json!({ "openIssueCount": { "totalCount": 3 }, "issues": { "nodes": nodes, "pageInfo": { "hasNextPage": true } } })
        ),
        ["issues"]
    );
}

#[test]
fn pulls_are_partial_only_when_an_open_pull_was_left_out() {
    let nodes = json!([node(1, "OPEN"), node(2, "OPEN"), node(3, "MERGED")]);
    assert!(partial(json!({ "openPullCount": { "totalCount": 2 }, "pullRequests": { "nodes": nodes, "pageInfo": { "hasNextPage": true } } })).is_empty());
    assert_eq!(
        partial(
            json!({ "openPullCount": { "totalCount": 3 }, "pullRequests": { "nodes": nodes, "pageInfo": { "hasNextPage": true } } })
        ),
        ["pulls"]
    );
}

#[test]
fn missing_open_count_keeps_the_next_page_rule() {
    assert_eq!(
        partial(json!({
            "issues": { "nodes": [node(1, "OPEN")], "pageInfo": { "hasNextPage": true } },
            "pullRequests": { "nodes": [node(1, "OPEN")], "pageInfo": { "hasNextPage": true } }
        })),
        ["issues", "pulls"]
    );
}

#[test]
fn labels_and_milestones_are_partial_whatever_the_counts_say() {
    assert_eq!(
        partial(json!({
            "openIssueCount": { "totalCount": 0 }, "openPullCount": { "totalCount": 0 },
            "labels": { "nodes": [], "pageInfo": { "hasNextPage": true } },
            "milestones": { "nodes": [], "pageInfo": { "hasNextPage": true } }
        })),
        ["labels", "milestones"]
    );
}

#[test]
fn repo_query_asks_for_open_counts_and_keeps_three_page_info_checks() {
    assert!(REPO_QUERY.contains("openIssueCount: issues(states: [OPEN]) { totalCount }"));
    assert!(REPO_QUERY.contains("openPullCount: pullRequests(states: [OPEN]) { totalCount }"));
    assert_eq!(REPO_QUERY.matches("pageInfo { hasNextPage }").count(), 3);
}
