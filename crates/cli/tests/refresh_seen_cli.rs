//! CLI-2 with WAIT-1 `since` (`refresh` records when items were first seen): `refresh_with` runs
//! in-process over a temp app data folder and a fake GitHub transport. The `refresh` that the CLI
//! runs must do what the Refresh button does, so an item keeps the time it first showed.

// The binary crate has no library target, so the sources are compiled in directly.
#[path = "../src/main.rs"]
mod app;
// `cli.rs` reads `super::parse_args`, so it sits at this root beside the parser's import.
#[path = "../src/cli.rs"]
#[allow(dead_code, clippy::duplicate_mod)]
mod cli;

#[allow(unused_imports)]
use app::{parse_args, Args};

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Mutex;

use cli::refresh_with;
use serde_json::{json, Value};
use switchboard_core::clock::FixedClock;
use switchboard_core::github::snapshot::SnapshotStore;
use switchboard_core::github::transport::{GitHubTransport, RestAnswer};
use switchboard_core::github::RepoSnapshot;
use switchboard_core::waiting::{Item, NEEDS_ME_LABEL};
use switchboard_core::{read, state_file, CoreError};

const T0: i64 = 1_800_000_000;
const REPO: &str = "owner/repo";

/// Every GraphQL read answers one open issue #7 labelled as needing me, except a repo named
/// `bad`, which fails. Every REST read is changed (200).
#[derive(Default)]
struct Labelled {
    log: Mutex<Vec<String>>,
}

impl GitHubTransport for Labelled {
    fn graphql(&self, _query: &str, variables: &Value) -> Result<Value, CoreError> {
        let name = variables["name"].as_str().unwrap_or("?");
        self.log.lock().unwrap().push(format!("graphql {name}"));
        if name == "bad" {
            return Err(CoreError::GitHub("boom".to_string()));
        }
        Ok(answer(&[NEEDS_ME_LABEL]))
    }

    fn rest_get(&self, path: &str, _etag: Option<&str>) -> Result<RestAnswer, CoreError> {
        self.log.lock().unwrap().push(format!("GET {path}"));
        Ok(RestAnswer {
            status: 200,
            etag: Some("\"e1\"".to_string()),
            body: json!([]),
        })
    }
}

/// One GraphQL answer: one open issue #7, with `labels` on it.
fn answer(labels: &[&str]) -> Value {
    let label_nodes: Vec<Value> = labels.iter().map(|name| json!({ "name": name })).collect();
    json!({
        "repository": {
            "isArchived": false,
            "labels": { "nodes": [] },
            "milestones": { "nodes": [] },
            "issues": {
                "pageInfo": { "hasNextPage": false, "endCursor": null },
                "nodes": [{
                    "number": 7,
                    "title": "Waiting for me",
                    "state": "OPEN",
                    "body": "",
                    "labels": { "nodes": label_nodes },
                    "milestone": null,
                    "timelineItems": { "nodes": [] }
                }]
            },
            "pullRequests": { "nodes": [] },
            "roadmap": null,
            "codeMap": null
        }
    })
}

fn scratch(tag: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("sb-seen-{tag}-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn save(data: &Path, repo: &str) {
    let snap = RepoSnapshot {
        repo: repo.to_string(),
        read_at: 1,
        etag: Some("\"old\"".to_string()),
        ..Default::default()
    };
    SnapshotStore::new(data).save(&snap).unwrap();
}

fn text(bytes: Vec<u8>) -> String {
    String::from_utf8(bytes).unwrap()
}

/// The stored seen times (`<data>/waiting/seen.json`).
fn seen(data: &Path) -> Vec<Item> {
    state_file::load(&data.join("waiting").join("seen.json")).unwrap()
}

/// The one item of `REPO`'s issue #7 in the seen file, `None` when there is none.
fn issue_seen(data: &Path) -> Option<Item> {
    seen(data)
        .into_iter()
        .find(|item| item.what.starts_with("owner/repo#7"))
}

#[test]
fn a_refresh_records_the_item_it_read_with_the_time_it_read_it() {
    let data = scratch("first");
    save(&data, REPO);
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = refresh_with(
        &Labelled::default(),
        &data,
        &FixedClock::at(T0),
        false,
        &mut out,
        &mut err,
    );
    assert_eq!(code, ExitCode::SUCCESS);
    assert_eq!(text(out), "owner/repo: refreshed\n");
    assert_eq!(text(err), "");
    assert_eq!(issue_seen(&data).expect("the item is recorded").since, T0);
}

#[test]
fn a_later_refresh_keeps_the_first_time_an_item_was_seen() {
    let data = scratch("later");
    save(&data, REPO);
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let clock = FixedClock::at(T0);
    let first = refresh_with(
        &Labelled::default(),
        &data,
        &clock,
        false,
        &mut out,
        &mut err,
    );
    assert_eq!(first, ExitCode::SUCCESS);

    clock.advance(600);
    let code = refresh_with(
        &Labelled::default(),
        &data,
        &clock,
        false,
        &mut out,
        &mut err,
    );
    assert_eq!(code, ExitCode::SUCCESS);

    let items = read::waiting::load(&data, T0 + 600).unwrap().items;
    let item = items
        .iter()
        .find(|item| item.what.starts_with("owner/repo#7"))
        .expect("the item is listed");
    assert_eq!(item.since, T0);
}

#[test]
fn a_refresh_where_one_repo_fails_still_records_the_repo_that_read() {
    let data = scratch("one-fails");
    save(&data, "a/bad");
    save(&data, REPO);
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = refresh_with(
        &Labelled::default(),
        &data,
        &FixedClock::at(T0),
        false,
        &mut out,
        &mut err,
    );
    assert_eq!(code, ExitCode::from(1));
    assert_eq!(text(err), "a/bad: failed: GitHub: boom\n");
    assert_eq!(issue_seen(&data).expect("the item is recorded").since, T0);
}

#[test]
fn a_seen_file_that_cannot_be_written_leaves_the_refresh_as_it_was() {
    let data = scratch("unwritable");
    save(&data, REPO);
    // `<data>/waiting` is a file, so the seen file cannot be made.
    std::fs::write(data.join("waiting"), "not a folder").unwrap();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = refresh_with(
        &Labelled::default(),
        &data,
        &FixedClock::at(T0),
        false,
        &mut out,
        &mut err,
    );
    assert_eq!(code, ExitCode::SUCCESS);
    assert_eq!(text(out), "owner/repo: refreshed\n");
    assert_eq!(text(err), "");
}
