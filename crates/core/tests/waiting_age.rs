//! Tests for GH-1 in Waiting on you: the view shows the stored snapshot's age beside its Refresh
//! button. `snapshot_age_minutes` is the oldest readable snapshot's age; the read model
//! (`read::waiting`) sends it as `ageMinutes`.

use std::path::{Path, PathBuf};

use switchboard_core::github::snapshot::SnapshotStore;
use switchboard_core::github::RepoSnapshot;
use switchboard_core::read;
use switchboard_core::waiting::snapshot_age_minutes;

const NOW: i64 = 1_800_000_000;

fn data_dir(tag: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let d = std::env::temp_dir().join(format!("sb-age-{tag}-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// A stored snapshot of `repo`, read at `read_at`.
fn store(data: &Path, repo: &str, read_at: i64) {
    SnapshotStore::new(data)
        .save(&RepoSnapshot {
            repo: repo.to_string(),
            read_at,
            ..Default::default()
        })
        .unwrap();
}

#[test]
fn the_age_is_the_oldest_snapshots_in_whole_minutes() {
    let data = data_dir("two");
    store(&data, "owner/new", NOW - 60);
    store(&data, "owner/old", NOW - 12 * 60 - 30);
    assert_eq!(snapshot_age_minutes(&data, NOW).unwrap(), Some(12));
}

#[test]
fn with_no_snapshot_there_is_no_age() {
    let data = data_dir("none");
    assert_eq!(snapshot_age_minutes(&data, NOW).unwrap(), None);
}

#[test]
fn the_read_model_sends_the_age_as_age_minutes() {
    let data = data_dir("answer");
    let sent = || serde_json::to_value(read::waiting::load(&data, NOW).unwrap()).unwrap();
    assert_eq!(sent()["ageMinutes"], serde_json::Value::Null);
    store(&data, "owner/new", NOW - 60);
    store(&data, "owner/old", NOW - 12 * 60 - 30);
    assert_eq!(sent()["ageMinutes"], 12);
}
