//! GH-1 and CLI-1 (`switchboard waiting` shows the snapshot's age): the age goes to stderr, one
//! line before the items, in both modes. Stdout is what it was (`waiting_reports_cli.rs`). The
//! binary runs against a temp data folder that holds the snapshots and local items.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::Value;
use switchboard_core::github::snapshot::SnapshotStore;
use switchboard_core::github::RepoSnapshot;
use switchboard_core::waiting::{Item, LocalItems, Source};

const AGE_PREFIX: &str = "switchboard waiting: snapshot ";
const AGE_SUFFIX: &str = " min old";

fn data_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("sb-wa-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn save(data: &Path, snaps: &[RepoSnapshot]) {
    let store = SnapshotStore::new(data);
    for snap in snaps {
        store.save(snap).unwrap();
    }
}

/// One repo read at `read_at`, with no items.
fn snapshot_read_at(read_at: i64) -> RepoSnapshot {
    RepoSnapshot {
        repo: "owner/app-a".to_string(),
        read_at,
        ..Default::default()
    }
}

fn switchboard(argv: &[&str], data: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_switchboard"))
        .args(argv)
        .env("SWITCHBOARD_DATA", data)
        .env("SWITCHBOARD_STATE", data)
        .env("FLEET_STATE_DIR", data.join("fleet-state"))
        .env_remove("FLEET_ROOT")
        .output()
        .expect("run switchboard")
}

fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

/// The stderr lines that mention the snapshot's age.
fn age_lines(out: &Output) -> Vec<String> {
    stderr(out)
        .lines()
        .filter(|line| line.contains("min old") || line.starts_with(AGE_PREFIX))
        .map(str::to_string)
        .collect()
}

/// Whether `line` is the age line with a whole number between the prefix and the suffix.
fn is_age_line(line: &str) -> bool {
    line.strip_prefix(AGE_PREFIX)
        .and_then(|rest| rest.strip_suffix(AGE_SUFFIX))
        .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
}

#[test]
fn waiting_text_says_the_snapshot_age_on_stderr_once() {
    let data = data_dir("text");
    save(&data, &[snapshot_read_at(2000)]);
    let out = switchboard(&["waiting"], &data);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
    let lines = age_lines(&out);
    assert_eq!(lines.len(), 1, "stderr: {}", stderr(&out));
    assert!(is_age_line(&lines[0]), "{}", lines[0]);
}

#[test]
fn waiting_json_says_the_snapshot_age_and_stdout_stays_a_json_array() {
    let data = data_dir("json");
    save(&data, &[snapshot_read_at(2000)]);
    let out = switchboard(&["waiting", "--json"], &data);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
    let lines = age_lines(&out);
    assert_eq!(lines.len(), 1, "stderr: {}", stderr(&out));
    assert!(is_age_line(&lines[0]), "{}", lines[0]);
    let parsed: Value = serde_json::from_str(&stdout(&out)).expect("stdout is JSON");
    assert!(parsed.is_array(), "{parsed}");
}

#[test]
fn a_local_item_with_no_snapshot_has_no_age_line() {
    let data = data_dir("local");
    LocalItems::new(&data)
        .add(Item {
            what: "Check the sync rule".to_string(),
            why: "Asked for by hand.".to_string(),
            source: Source::GuardedAction {
                text: "check the sync rule".to_string(),
            },
            link: "local".to_string(),
            action: "Confirm in the app".to_string(),
            since: 2000,
        })
        .unwrap();
    let out = switchboard(&["waiting"], &data);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
    assert!(
        stdout(&out).contains("Check the sync rule"),
        "{}",
        stdout(&out)
    );
    assert_eq!(age_lines(&out), Vec::<String>::new(), "{}", stderr(&out));
}
