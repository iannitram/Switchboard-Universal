//! Tests for WAIT-1 `since` after a merge (GH-3): `merge` records the items the re-read gives,
//! so an item keeps the time it first showed where the window's poll has not run since, or
//! never runs. The stub `merge_pr.py` and the helpers are those of `gh_merge.rs`.

use std::path::{Path, PathBuf};

use serde_json::{json, Value};
use switchboard_core::clock::FixedClock;
use switchboard_core::github::merge::{merge, MergeJob};
use switchboard_core::github::poll::Poller;
use switchboard_core::github::snapshot::SnapshotStore;
use switchboard_core::github::transport::{GitHubTransport, RestAnswer};
use switchboard_core::github::{Issue, PullRequest, RepoSnapshot, ReviewVerdict};
use switchboard_core::read;
use switchboard_core::rules::{Caller, Face, Role};
use switchboard_core::waiting::{record_seen, Item};
use switchboard_core::CoreError;

const HEAD: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
const T0: i64 = 1_800_000_000;
const T1: i64 = T0 + 600;
const REPO: &str = "o/r";

const STUB: &str = r#"import json, os, sys
here = os.path.dirname(os.path.abspath(__file__))
args = sys.argv[1:]
with open(os.path.join(here, "calls.log"), "a") as f:
    f.write(json.dumps(args) + "\n")
code = os.path.join(here, "exit-" + args[-1].lstrip("-"))
code = int(open(code).read()) if os.path.exists(code) else 0
if code:
    print("REFUSED: branch is behind main")
sys.exit(code)
"#;

/// GraphQL answers one open issue #7 labelled as needing me; REST is never used.
struct Fake;

impl GitHubTransport for Fake {
    fn graphql(&self, _query: &str, _variables: &Value) -> Result<Value, CoreError> {
        Ok(json!({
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
                        "labels": { "nodes": [{ "name": "needs-ian" }] },
                        "milestone": null,
                        "timelineItems": { "nodes": [] }
                    }]
                },
                "pullRequests": { "nodes": [] },
                "roadmap": null,
                "codeMap": null
            }
        }))
    }

    fn rest_get(&self, _path: &str, _etag: Option<&str>) -> Result<RestAnswer, CoreError> {
        Err(CoreError::GitHub("no REST here".to_string()))
    }
}

/// A temp pipeline root with the stub at `tools/merge-pr/merge_pr.py`, and a clone folder.
/// Returns (root, stub dir, clone).
fn setup(tag: &str) -> (PathBuf, PathBuf, PathBuf) {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = std::env::temp_dir().join(format!("sb-merge-{tag}-{}-{nanos}", std::process::id()));
    let dir = root.join("tools").join("merge-pr");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("merge_pr.py"), STUB).unwrap();
    let clone = root.join("clone");
    std::fs::create_dir_all(&clone).unwrap();
    (root, dir, clone)
}

/// PR 71 on branch `feat-x`, a PASS on its head and CI green.
fn passing_pr() -> PullRequest {
    PullRequest {
        number: 71,
        head_sha: HEAD.to_string(),
        head_ref: "feat-x".to_string(),
        verdicts: vec![ReviewVerdict {
            verdict: "PASS".to_string(),
            sha: HEAD.to_string(),
            needs_me: false,
        }],
        ci_on_head: "success".to_string(),
        ..Default::default()
    }
}

fn pm() -> Caller {
    Caller {
        face: Face::Cli,
        role: Some(Role::ProjectManager),
        in_job_worktree: false,
        confirmed_in_app: false,
    }
}

/// Run `merge` for `pr` at `T1`, over the snapshot store in `data`.
fn run(root: &Path, clone: &Path, data: &Path, pr: &PullRequest) -> Result<(), CoreError> {
    let store = SnapshotStore::new(data);
    let clock = FixedClock::at(T1);
    let poller = Poller {
        transport: &Fake,
        store: &store,
        clock: &clock,
        repos: vec![REPO.to_string()],
    };
    let job = MergeJob {
        pipeline_root: root,
        clone,
        repo: REPO,
        pr,
        carried_over: false,
    };
    merge(&pm(), &job, &poller)
}

/// Store a snapshot read at `T0`, its open issue #7 labelled as needing me.
fn store_at_t0(data: &Path) {
    let snap = RepoSnapshot {
        repo: REPO.to_string(),
        read_at: T0,
        issues: vec![Issue {
            number: 7,
            title: "Waiting for me".to_string(),
            state: "open".to_string(),
            labels: vec!["needs-ian".to_string()],
            ..Issue::default()
        }],
        ..RepoSnapshot::default()
    };
    SnapshotStore::new(data).save(&snap).unwrap();
}

/// `<data>/waiting/seen.json`.
fn seen_path(data: &Path) -> PathBuf {
    data.join("waiting").join("seen.json")
}

/// The `since` of each item of issue #7 that `seen.json` holds.
fn seen_since(data: &Path) -> Vec<i64> {
    let text = std::fs::read_to_string(seen_path(data)).unwrap();
    let items: Vec<Item> = serde_json::from_str(&text).unwrap();
    items
        .into_iter()
        .filter(|item| item.what.starts_with("o/r#7"))
        .map(|item| item.since)
        .collect()
}

#[test]
fn the_store_names_its_data_folder() {
    let data = Path::new("some").join("data");
    assert_eq!(SnapshotStore::new(&data).data_dir(), Some(data.as_path()));
}

#[test]
fn a_merge_keeps_the_since_an_item_already_has() {
    let (root, _dir, clone) = setup("seen-keep");
    let data = root.join("data");
    store_at_t0(&data);
    record_seen(&data).unwrap();

    run(&root, &clone, &data, &passing_pr()).unwrap();

    let stored = SnapshotStore::new(&data).load(REPO).unwrap().unwrap();
    assert_eq!(stored.read_at, T1);
    assert_eq!(seen_since(&data), [T0]);
    let answer = read::waiting::load(&data, T1).unwrap();
    let item = answer
        .items
        .iter()
        .find(|item| item.what.starts_with("o/r#7"))
        .unwrap();
    assert_eq!(item.since, T0);
}

#[test]
fn a_merge_records_a_first_item_at_the_re_reads_time() {
    let (root, _dir, clone) = setup("seen-new");
    let data = root.join("data");

    run(&root, &clone, &data, &passing_pr()).unwrap();

    assert_eq!(seen_since(&data), [T1]);
}

#[test]
fn a_record_that_fails_leaves_the_merge_done() {
    let (root, _dir, clone) = setup("seen-unwritable");
    let data = root.join("data");
    store_at_t0(&data);
    // `<data>/waiting` is a file, so the seen file cannot be made.
    std::fs::write(data.join("waiting"), "not a folder").unwrap();

    run(&root, &clone, &data, &passing_pr()).unwrap();

    let stored = SnapshotStore::new(&data).load(REPO).unwrap().unwrap();
    assert_eq!(stored.read_at, T1);
}

#[test]
fn a_merge_that_does_not_happen_records_nothing() {
    let (root, dir, clone) = setup("seen-refused");
    let data = root.join("data");
    store_at_t0(&data);

    let no_pass = PullRequest {
        verdicts: vec![],
        ..passing_pr()
    };
    let refused = run(&root, &clone, &data, &no_pass);
    assert!(matches!(refused, Err(CoreError::Refused(_))));
    assert!(!seen_path(&data).exists());

    std::fs::write(dir.join("exit-push"), "1").unwrap();
    let failed = run(&root, &clone, &data, &passing_pr());
    assert!(matches!(failed, Err(CoreError::Refused(_))));
    assert!(!seen_path(&data).exists());
}
