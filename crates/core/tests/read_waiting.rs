//! The Waiting on you read model (`read::waiting`): the answer and its warnings.

use std::path::PathBuf;

use switchboard_core::github::snapshot::SnapshotStore;
use switchboard_core::github::{Issue, RepoSnapshot};
use switchboard_core::read::waiting::load;

/// 2026-11-08T07:00:00Z
const NOW: i64 = 1_794_121_200;

fn data_dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sb-readw-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn a_corrupt_snapshot_is_a_warning_and_the_good_repo_gives_its_items() {
    let dir = data_dir("corrupt");
    let store = SnapshotStore::new(&dir);
    let snap = RepoSnapshot {
        repo: "owner/good".to_string(),
        read_at: NOW - 60,
        issues: vec![Issue {
            number: 3,
            title: "Name the app".to_string(),
            state: "open".to_string(),
            labels: vec!["needs-ian".to_string()],
            ..Issue::default()
        }],
        ..RepoSnapshot::default()
    };
    store.save(&snap).unwrap();
    let bad = store.path_for("owner/bad");
    std::fs::write(&bad, "[1, 2").unwrap();

    let answer = load(&dir, NOW).unwrap();

    let whats: Vec<&str> = answer.items.iter().map(|i| i.what.as_str()).collect();
    assert_eq!(whats, vec!["owner/good#3: Name the app"]);
    assert_eq!(answer.warnings.len(), 1);
    let path = bad.display().to_string();
    assert_eq!(answer.warnings[0].file, path);
    assert!(answer.warnings[0].reason.contains(&path));
    assert!(!answer.nothing_read);
}

#[test]
fn no_snapshot_and_no_local_items_is_nothing_read() {
    let answer = load(&data_dir("empty"), NOW).unwrap();
    assert!(answer.nothing_read);
    assert!(answer.items.is_empty());
    assert!(answer.warnings.is_empty());
}

#[test]
fn a_stale_priority_copy_alone_gives_its_item_and_nothing_read() {
    let dir = data_dir("priority");
    std::fs::write(
        dir.join("priority.json"),
        r#"{"updated_at":"2026-10-01T00:00:00Z","order":["owner/good"]}"#,
    )
    .unwrap();
    let answer = load(&dir, NOW).unwrap();
    assert!(answer.nothing_read);
    let whats: Vec<&str> = answer.items.iter().map(|i| i.what.as_str()).collect();
    assert_eq!(whats, vec!["Refresh the priority copy"]);
    assert!(answer.items[0].why.contains("days old"));
}

#[test]
fn the_answer_serializes_with_items_warnings_and_age_only() {
    let value = serde_json::to_value(load(&data_dir("keys"), NOW).unwrap()).unwrap();
    let mut keys: Vec<&String> = value.as_object().unwrap().keys().collect();
    keys.sort();
    assert_eq!(keys, vec!["ageMinutes", "items", "warnings"]);
}
