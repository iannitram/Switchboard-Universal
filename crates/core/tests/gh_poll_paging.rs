//! GH-1, SKY-2, SKY-5: the poll reads a repo's issues past the first 100, page by page.

use serde_json::{json, Value};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Mutex;
use switchboard_core::clock::FixedClock;
use switchboard_core::github::poll::{Poller, ISSUES_PAGE_QUERY, MAX_ISSUE_PAGES, REPO_QUERY};
use switchboard_core::github::snapshot::SnapshotStore;
use switchboard_core::github::transport::{GitHubTransport, RestAnswer};
use switchboard_core::github::RepoSnapshot;
use switchboard_core::CoreError;

const T0: i64 = 1_800_000_000;

/// Answers GraphQL from `answers` in turn; when they are used up it repeats `always`.
#[derive(Default)]
struct Fake {
    answers: Mutex<VecDeque<Result<Value, CoreError>>>,
    always: Option<Value>,
    log: Mutex<Vec<(String, Value)>>,
}

impl GitHubTransport for Fake {
    fn graphql(&self, query: &str, variables: &Value) -> Result<Value, CoreError> {
        self.log
            .lock()
            .unwrap()
            .push((query.to_string(), variables.clone()));
        match self.answers.lock().unwrap().pop_front() {
            Some(answer) => answer,
            None => Ok(self.always.clone().expect("one request too many")),
        }
    }

    fn rest_get(&self, _path: &str, _etag: Option<&str>) -> Result<RestAnswer, CoreError> {
        panic!("after_write sends no REST check")
    }
}

/// One page holding the issues `numbers`, with `page_info` as its `pageInfo` (none when null).
fn page(numbers: std::ops::RangeInclusive<u64>, page_info: Value) -> Value {
    let nodes: Vec<Value> = numbers
        .map(|n| json!({ "number": n, "title": format!("t{n}"), "state": "OPEN" }))
        .collect();
    let mut issues = json!({ "nodes": nodes });
    if !page_info.is_null() {
        issues["pageInfo"] = page_info;
    }
    json!({ "repository": { "issues": issues } })
}

fn more(cursor: &str) -> Value {
    json!({ "hasNextPage": true, "endCursor": cursor })
}

fn last() -> Value {
    json!({ "hasNextPage": false, "endCursor": "end" })
}

fn fake(answers: Vec<Result<Value, CoreError>>) -> Fake {
    Fake {
        answers: Mutex::new(answers.into()),
        ..Default::default()
    }
}

fn temp_dir(tag: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let d = std::env::temp_dir().join(format!("sb-{tag}-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn read(t: &Fake, store: &SnapshotStore) -> Result<(), CoreError> {
    let clock = FixedClock::at(T0);
    Poller {
        transport: t,
        store,
        clock: &clock,
        repos: vec!["o/a".to_string()],
    }
    .after_write("o/a")
}

fn numbers(store: &SnapshotStore) -> Vec<u64> {
    let snap = store.load("o/a").unwrap().unwrap();
    snap.issues.iter().map(|i| i.number).collect()
}

#[test]
fn a_second_page_is_read_after_the_first_cursor_and_all_issues_are_stored_sorted() {
    // Newest updates come first, so the second page holds the lower numbers.
    let t = fake(vec![
        Ok(page(51..=150, more("c1"))),
        Ok(page(1..=50, last())),
    ]);
    let store = SnapshotStore::new(&temp_dir("two"));
    read(&t, &store).unwrap();
    assert_eq!(numbers(&store), (1..=150).collect::<Vec<u64>>());
    let log = t.log.lock().unwrap();
    assert_eq!(log.len(), 2);
    assert_eq!(log[0].0, REPO_QUERY);
    assert_eq!(log[0].1, json!({"owner": "o", "name": "a"}));
    assert_eq!(log[1].0, ISSUES_PAGE_QUERY);
    assert_eq!(log[1].1, json!({"owner": "o", "name": "a", "after": "c1"}));
}

#[test]
fn each_page_is_asked_after_the_cursor_of_the_one_before_it() {
    let t = fake(vec![
        Ok(page(1..=1, more("c1"))),
        Ok(page(2..=2, more("c2"))),
        Ok(page(3..=3, last())),
    ]);
    let store = SnapshotStore::new(&temp_dir("three"));
    read(&t, &store).unwrap();
    assert_eq!(numbers(&store), vec![1, 2, 3]);
    let log = t.log.lock().unwrap();
    assert_eq!(log[1].1["after"], "c1");
    assert_eq!(log[2].1["after"], "c2");
}

#[test]
fn no_next_page_or_no_page_info_is_one_request() {
    for (tag, page_info) in [("false", last()), ("missing", Value::Null)] {
        let t = fake(vec![Ok(page(1..=3, page_info))]);
        let store = SnapshotStore::new(&temp_dir(tag));
        read(&t, &store).unwrap();
        assert_eq!(t.log.lock().unwrap().len(), 1, "{tag}");
        assert_eq!(numbers(&store), vec![1, 2, 3], "{tag}");
    }
}

#[test]
fn a_repo_that_always_has_more_is_asked_max_issue_pages_times() {
    let t = Fake {
        always: Some(page(1..=1, more("again"))),
        ..Default::default()
    };
    let store = SnapshotStore::new(&temp_dir("bound"));
    read(&t, &store).unwrap();
    assert_eq!(MAX_ISSUE_PAGES, 10);
    assert_eq!(t.log.lock().unwrap().len(), MAX_ISSUE_PAGES);
    // Every page held the same issue: it is stored once.
    assert_eq!(numbers(&store), vec![1]);
}

#[test]
fn an_issue_met_on_two_pages_is_stored_once_as_last_read() {
    // Issue 3 was updated between the two reads, so the list moved and 2 came again.
    let mut second = page(1..=2, last());
    second["repository"]["issues"]["nodes"][1]["title"] = json!("read again");
    let t = fake(vec![Ok(page(2..=4, more("c1"))), Ok(second)]);
    let store = SnapshotStore::new(&temp_dir("twice"));
    read(&t, &store).unwrap();
    assert_eq!(numbers(&store), vec![1, 2, 3, 4]);
    let snap = store.load("o/a").unwrap().unwrap();
    assert_eq!(snap.issues[1].title, "read again");
}

#[test]
fn more_pages_named_without_a_cursor_stop_the_read_and_store_what_was_read() {
    for (tag, info) in [
        ("null", json!({ "hasNextPage": true, "endCursor": null })),
        ("none", json!({ "hasNextPage": true })),
    ] {
        let t = fake(vec![Ok(page(1..=100, info))]);
        let store = SnapshotStore::new(&temp_dir(tag));
        read(&t, &store).unwrap();
        assert_eq!(t.log.lock().unwrap().len(), 1, "{tag}");
        assert_eq!(numbers(&store).len(), 100, "{tag}");
    }
}

#[test]
fn a_failing_second_page_returns_the_error_and_keeps_the_stored_snapshot() {
    let failures = [
        ("error", Err(CoreError::GitHub("boom".to_string()))),
        ("null", Ok(json!({ "repository": null }))),
    ];
    for (tag, failure) in failures {
        let t = fake(vec![Ok(page(1..=100, more("c1"))), failure]);
        let store = SnapshotStore::new(&temp_dir(tag));
        let old = RepoSnapshot {
            repo: "o/a".to_string(),
            read_at: T0 - 60,
            etag: Some("\"e1\"".to_string()),
            ..Default::default()
        };
        store.save(&old).unwrap();
        assert!(
            matches!(read(&t, &store), Err(CoreError::GitHub(_))),
            "{tag}"
        );
        assert_eq!(store.load("o/a").unwrap().unwrap(), old, "{tag}");
    }
}
