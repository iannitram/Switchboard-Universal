//! The errors read model (`read::errors`): the fleet errors, the open IT tickets and the warnings.

use std::path::PathBuf;

use switchboard_core::github::snapshot::SnapshotStore;
use switchboard_core::github::{Issue, RepoSnapshot};
use switchboard_core::read::errors::load;

const RECORD: &str =
    r#"{"command":["fleet","budget"],"exit_code":3,"stderr":"boom","reason":{"kind":"exit"}}"#;

fn data_dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sb-reade-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn a_damaged_line_is_counted_and_named_and_the_good_records_are_read() {
    let dir = data_dir("damaged");
    std::fs::write(
        dir.join("fleet-errors.jsonl"),
        format!("{RECORD}\n{{not a record\n"),
    )
    .unwrap();

    let answer = load(&dir).unwrap();

    assert_eq!(answer.fleet_errors.len(), 1);
    assert_eq!(answer.fleet_errors[0].command, ["fleet", "budget"]);
    assert_eq!(answer.skipped_lines, 1);
    assert_eq!(answer.warnings.len(), 1);
    assert!(answer.warnings[0].file.ends_with("fleet-errors.jsonl"));
    assert_eq!(answer.warnings[0].reason, "1 line(s) did not read");
}

#[test]
fn a_corrupt_snapshot_is_a_warning_and_the_other_repos_give_their_tickets() {
    let dir = data_dir("corrupt");
    let store = SnapshotStore::new(&dir);
    let snap = RepoSnapshot {
        repo: "owner/good".to_string(),
        issues: vec![Issue {
            number: 12,
            title: "IT: budget file missing".to_string(),
            state: "open".to_string(),
            labels: vec!["it".to_string()],
            ..Issue::default()
        }],
        ..RepoSnapshot::default()
    };
    store.save(&snap).unwrap();
    let bad = store.path_for("owner/bad");
    std::fs::write(&bad, "[1, 2").unwrap();

    let answer = load(&dir).unwrap();

    let tickets: Vec<u64> = answer.it_tickets.iter().map(|t| t.number).collect();
    assert_eq!(tickets, [12]);
    assert_eq!(answer.warnings.len(), 1);
    assert_eq!(answer.warnings[0].file, bad.display().to_string());
}

#[test]
fn no_snapshot_gives_no_tickets_and_no_error() {
    let answer = load(&data_dir("empty")).unwrap();
    assert!(answer.it_tickets.is_empty());
    assert!(answer.fleet_errors.is_empty());
    assert!(answer.warnings.is_empty());
}

#[test]
fn to_json_has_the_three_keys_and_no_warnings() {
    let dir = data_dir("keys");
    std::fs::write(dir.join("fleet-errors.jsonl"), "{not a record\n").unwrap();
    let value = load(&dir).unwrap().to_json();
    let mut keys: Vec<&String> = value.as_object().unwrap().keys().collect();
    keys.sort();
    assert_eq!(keys, ["fleet_errors", "it_tickets", "skipped_lines"]);
}
