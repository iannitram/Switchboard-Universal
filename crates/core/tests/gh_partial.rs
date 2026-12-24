//! GH-1: a read cut short at one of its caps marks the snapshot partial.

use serde_json::{json, Value};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Mutex;
use switchboard_core::clock::FixedClock;
use switchboard_core::github::poll::{
    cap_of, parse_repo, Poller, ISSUES_CAP, LABELS_CAP, MILESTONES_CAP, PULLS_CAP, REPO_QUERY,
};
use switchboard_core::github::snapshot::SnapshotStore;
use switchboard_core::github::transport::{GitHubTransport, RestAnswer};
use switchboard_core::github::RepoSnapshot;
use switchboard_core::CoreError;

const T0: i64 = 1_800_000_000;

/// Answers GraphQL from `answers` in turn; when they are used up it repeats `always`.
/// Every REST check answers 304.
#[derive(Default)]
struct Fake {
    answers: Mutex<VecDeque<Value>>,
    always: Option<Value>,
}

impl GitHubTransport for Fake {
    fn graphql(&self, _query: &str, _variables: &Value) -> Result<Value, CoreError> {
        match self.answers.lock().unwrap().pop_front() {
            Some(answer) => Ok(answer),
            None => Ok(self.always.clone().expect("one request too many")),
        }
    }

    fn rest_get(&self, _path: &str, _etag: Option<&str>) -> Result<RestAnswer, CoreError> {
        Ok(RestAnswer {
            status: 304,
            etag: None,
            body: Value::Null,
        })
    }
}

/// One page holding issue `number`, with `page_info` as the issue list's `pageInfo`.
fn page(number: u64, page_info: Value) -> Value {
    json!({ "repository": { "issues": {
        "nodes": [{ "number": number, "title": "t", "state": "OPEN" }],
        "pageInfo": page_info,
    } } })
}

fn more(cursor: &str) -> Value {
    json!({ "hasNextPage": true, "endCursor": cursor })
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

fn read(t: &Fake, tag: &str) -> RepoSnapshot {
    let store = SnapshotStore::new(&temp_dir(tag));
    let clock = FixedClock::at(T0);
    Poller {
        transport: t,
        store: &store,
        clock: &clock,
        repos: vec!["o/a".to_string()],
    }
    .after_write("o/a")
    .unwrap();
    store.load("o/a").unwrap().unwrap()
}

fn answers(answers: Vec<Value>) -> Fake {
    Fake {
        answers: Mutex::new(answers.into()),
        ..Default::default()
    }
}

/// The `partial` of an answer whose lists named in `cut` say there is a next page.
fn partial_of(cut: &[&str]) -> Vec<String> {
    let mut repository = json!({});
    for list in cut {
        repository[*list] = json!({ "nodes": [], "pageInfo": { "hasNextPage": true } });
    }
    let data = json!({ "repository": repository });
    parse_repo("o/a", &data, T0).unwrap().partial
}

#[test]
fn parse_repo_names_the_lists_with_a_next_page_in_a_fixed_order() {
    assert_eq!(partial_of(&["labels"]), ["labels"]);
    assert_eq!(
        partial_of(&["pullRequests", "milestones", "labels", "issues"]),
        ["issues", "labels", "milestones", "pulls"]
    );
    assert_eq!(partial_of(&[]), Vec::<String>::new());
    let whole = json!({ "repository": {
        "issues": { "nodes": [], "pageInfo": { "hasNextPage": false } },
        "labels": { "nodes": [] },
    } });
    assert!(parse_repo("o/a", &whole, T0).unwrap().partial.is_empty());
}

#[test]
fn a_read_stopped_at_the_page_bound_is_partial_in_issues() {
    let t = Fake {
        always: Some(page(1, more("again"))),
        ..Default::default()
    };
    assert_eq!(read(&t, "partial-bound").partial, ["issues"]);
}

#[test]
fn a_read_that_reaches_the_last_page_is_whole() {
    let last = json!({ "hasNextPage": false, "endCursor": "end" });
    let t = answers(vec![page(2, more("c1")), page(1, last)]);
    let snap = read(&t, "partial-two");
    assert!(snap.partial.is_empty(), "{:?}", snap.partial);
    assert_eq!(snap.issues.len(), 2);
}

#[test]
fn a_read_whose_last_allowed_page_names_no_next_page_is_whole() {
    // Ten pages, the bound: the tenth says it is the last, so nothing was cut.
    let mut pages: Vec<Value> = (0..9)
        .map(|i| page(10 - i, more(&format!("c{i}"))))
        .collect();
    pages.push(page(1, json!({ "hasNextPage": false, "endCursor": "end" })));
    let t = answers(pages);
    let snap = read(&t, "partial-ten");
    assert!(snap.partial.is_empty(), "{:?}", snap.partial);
    assert_eq!(snap.issues.len(), 10);
    assert!(t.answers.lock().unwrap().is_empty());
}

#[test]
fn a_later_whole_read_clears_the_stored_partial() {
    let store = SnapshotStore::new(&temp_dir("partial-clear"));
    let clock = FixedClock::at(T0);
    let t = answers(vec![
        json!({ "repository": {
            "issues": { "nodes": [], "pageInfo": { "hasNextPage": false } },
            "labels": { "nodes": [], "pageInfo": { "hasNextPage": true } },
        } }),
        json!({ "repository": {
            "issues": { "nodes": [], "pageInfo": { "hasNextPage": false } },
            "labels": { "nodes": [], "pageInfo": { "hasNextPage": false } },
        } }),
    ]);
    let poller = Poller {
        transport: &t,
        store: &store,
        clock: &clock,
        repos: vec!["o/a".to_string()],
    };
    poller.after_write("o/a").unwrap();
    assert_eq!(store.load("o/a").unwrap().unwrap().partial, ["labels"]);
    poller.after_write("o/a").unwrap();
    assert!(store.load("o/a").unwrap().unwrap().partial.is_empty());
}

#[test]
fn a_next_page_named_without_a_cursor_is_partial_in_issues() {
    let t = answers(vec![page(1, json!({ "hasNextPage": true }))]);
    assert_eq!(read(&t, "partial-none").partial, ["issues"]);
    // Met on a later page too.
    let t = answers(vec![
        page(2, more("c1")),
        page(1, json!({ "hasNextPage": true, "endCursor": null })),
    ]);
    assert_eq!(read(&t, "partial-later").partial, ["issues"]);
}

#[test]
fn a_snapshot_stored_without_the_field_loads_as_whole() {
    let store = SnapshotStore::new(&temp_dir("partial-old"));
    let path = store.path_for("o/a");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut old = serde_json::to_value(RepoSnapshot {
        repo: "o/a".to_string(),
        read_at: T0,
        ..Default::default()
    })
    .unwrap();
    old.as_object_mut().unwrap().remove("partial").unwrap();
    std::fs::write(&path, old.to_string()).unwrap();
    assert!(store.load("o/a").unwrap().unwrap().partial.is_empty());
}

#[test]
fn an_unchanged_answer_keeps_the_stored_partial() {
    let store = SnapshotStore::new(&temp_dir("partial-304"));
    let old = RepoSnapshot {
        repo: "o/a".to_string(),
        read_at: T0 - 600,
        partial: vec!["labels".to_string()],
        ..Default::default()
    };
    store.save(&old).unwrap();
    let t = Fake::default();
    let clock = FixedClock::at(T0);
    let read = Poller {
        transport: &t,
        store: &store,
        clock: &clock,
        repos: vec!["o/a".to_string()],
    }
    .tick()
    .unwrap();
    assert_eq!(read, ["o/a"]);
    let snap = store.load("o/a").unwrap().unwrap();
    assert_eq!((snap.read_at, snap.partial), (T0, old.partial));
}

#[test]
fn each_capped_list_has_its_cap_and_the_query_asks_for_the_next_page() {
    assert_eq!(cap_of("issues"), Some(1000));
    assert_eq!(cap_of("labels"), Some(100));
    assert_eq!(cap_of("milestones"), Some(50));
    assert_eq!(cap_of("pulls"), Some(50));
    assert_eq!(cap_of("x"), None);
    assert_eq!(
        (ISSUES_CAP, LABELS_CAP, MILESTONES_CAP, PULLS_CAP),
        (1000, 100, 50, 50)
    );
    assert_eq!(REPO_QUERY.matches("pageInfo { hasNextPage }").count(), 3);
    // The caps are the sizes the query asks for.
    for asked in [
        format!("labels(first: {LABELS_CAP})"),
        format!("milestones(first: {MILESTONES_CAP},"),
        format!("pullRequests(first: {PULLS_CAP},"),
    ] {
        assert!(REPO_QUERY.contains(&asked), "{asked}");
    }
}
