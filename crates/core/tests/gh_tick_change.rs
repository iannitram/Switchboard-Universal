//! The tick's unchanged answer sets `read_at` and the ETag on the snapshot that is in the file at
//! that moment (`SnapshotStore::change`), so a snapshot another writer saved meanwhile is kept.

use serde_json::{json, Value};
use std::path::PathBuf;
use switchboard_core::clock::FixedClock;
use switchboard_core::github::poll::Poller;
use switchboard_core::github::snapshot::{Issue, SnapshotStore};
use switchboard_core::github::transport::{GitHubTransport, RestAnswer};
use switchboard_core::github::RepoSnapshot;
use switchboard_core::CoreError;

const T0: i64 = 1_800_000_000;

/// The unchanged check answers 304; while it runs, `meanwhile` is saved through a store of its
/// own over the same folder, as another process would.
struct Fake {
    data: PathBuf,
    meanwhile: Option<RepoSnapshot>,
}

impl GitHubTransport for Fake {
    fn graphql(&self, _query: &str, _variables: &Value) -> Result<Value, CoreError> {
        panic!("an unchanged repo is not read again")
    }

    fn rest_get(&self, _path: &str, _etag: Option<&str>) -> Result<RestAnswer, CoreError> {
        if let Some(snap) = &self.meanwhile {
            SnapshotStore::new(&self.data).save(snap)?;
        }
        Ok(RestAnswer {
            status: 304,
            etag: Some("\"e2\"".to_string()),
            body: json!(null),
        })
    }
}

fn data_dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sb-tick-change-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn snapshot(issues: &[u64]) -> RepoSnapshot {
    RepoSnapshot {
        repo: "o/a".to_string(),
        read_at: T0,
        etag: Some("\"e1\"".to_string()),
        issues: issues
            .iter()
            .map(|&number| Issue {
                number,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

/// Save one issue, then tick ten minutes later with `meanwhile` saved during the check.
fn tick(data: PathBuf, meanwhile: Option<RepoSnapshot>) -> (Vec<String>, RepoSnapshot) {
    let store = SnapshotStore::new(&data);
    store.save(&snapshot(&[1])).unwrap();
    let clock = FixedClock::at(T0);
    clock.advance(600);
    let transport = Fake { data, meanwhile };
    let read = Poller {
        transport: &transport,
        store: &store,
        clock: &clock,
        repos: vec!["o/a".to_string()],
    }
    .tick()
    .unwrap();
    (read, store.load("o/a").unwrap().unwrap())
}

#[test]
fn a_snapshot_saved_during_the_unchanged_check_is_kept() {
    let (_, now) = tick(data_dir("kept"), Some(snapshot(&[1, 2])));
    let mut want = snapshot(&[1, 2]);
    want.read_at = T0 + 600;
    want.etag = Some("\"e2\"".to_string());
    assert_eq!(now, want);
}

#[test]
fn an_unchanged_repo_is_listed_as_read_and_leaves_no_lock_file() {
    let data = data_dir("listed");
    let (read, now) = tick(data.clone(), None);
    assert_eq!(read, ["o/a"]);
    assert_eq!(now.read_at, T0 + 600);
    let names: Vec<_> = std::fs::read_dir(data.join("snapshot"))
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(names, ["o__a.json"]);
}
