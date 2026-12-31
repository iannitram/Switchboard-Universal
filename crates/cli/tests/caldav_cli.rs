use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::Value;

static SEQ: AtomicU64 = AtomicU64::new(0);

fn temp_dir(label: &str) -> PathBuf {
    let id = SEQ.fetch_add(1, Ordering::Relaxed);
    let dir =
        std::env::temp_dir().join(format!("sb-caldav-cli-{}-{label}-{id}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("mkdir");
    dir
}

fn write_ics(dir: &std::path::Path, file: &str, uid: &str, summary: &str) {
    let body = format!(
        "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Switchboard//Test//EN\r\n\
         BEGIN:VTODO\r\nUID:{uid}\r\nSUMMARY:{summary}\r\nSTATUS:NEEDS-ACTION\r\n\
         END:VTODO\r\nEND:VCALENDAR\r\n"
    );
    fs::write(dir.join(file), body).expect("write ics");
}

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_switchboard"))
}

#[test]
fn list_and_carry_since_and_complete_end_to_end() {
    let root = temp_dir("e2e");
    let cal_dir = root.join("cal");
    let data_dir = root.join("data");
    fs::create_dir_all(&cal_dir).unwrap();
    fs::create_dir_all(&data_dir).unwrap();
    write_ics(&cal_dir, "t1.ics", "task-1", "Review release notes");

    let out1 = bin()
        .args([
            "--json",
            "caldav",
            "list",
            "--caldav-dir",
            cal_dir.to_str().unwrap(),
            "--data-dir",
            data_dir.to_str().unwrap(),
            "--now",
            "1000",
        ])
        .output()
        .expect("run list 1");
    assert_eq!(out1.status.code(), Some(0));
    let v1: Value = serde_json::from_slice(&out1.stdout).expect("json 1");
    assert_eq!(v1["count"], 1);
    assert_eq!(v1["newly_seen"], 1);
    assert_eq!(v1["items"][0]["since"], 1000);

    // Second list carries since=1000 at now=2500.
    let out2 = bin()
        .args([
            "caldav",
            "list",
            "--caldav-dir",
            cal_dir.to_str().unwrap(),
            "--data-dir",
            data_dir.to_str().unwrap(),
            "--now",
            "2500",
            "--json",
        ])
        .output()
        .expect("run list 2");
    assert_eq!(out2.status.code(), Some(0));
    let v2: Value = serde_json::from_slice(&out2.stdout).expect("json 2");
    assert_eq!(v2["carried_seen"], 1);
    assert_eq!(v2["items"][0]["since"], 1000);

    // Complete task-1 via caldav: prefix.
    let done = bin()
        .args([
            "--role",
            "project-manager",
            "caldav",
            "complete",
            "--caldav-dir",
            cal_dir.to_str().unwrap(),
            "--data-dir",
            data_dir.to_str().unwrap(),
            "--uid",
            "caldav:task-1",
            "--completed-utc",
            "20261231T150000Z",
            "--now",
            "3000",
            "--json",
        ])
        .output()
        .expect("run complete");
    assert_eq!(done.status.code(), Some(0));
    let vd: Value = serde_json::from_slice(&done.stdout).expect("json done");
    assert_eq!(vd["completed"], true);
    assert_eq!(vd["uid"], "task-1");

    // Subsequent list shows 0 open tasks.
    let out3 = bin()
        .args([
            "caldav",
            "list",
            "--caldav-dir",
            cal_dir.to_str().unwrap(),
            "--data-dir",
            data_dir.to_str().unwrap(),
            "--now",
            "3100",
            "--json",
        ])
        .output()
        .expect("run list 3");
    assert_eq!(out3.status.code(), Some(0));
    let v3: Value = serde_json::from_slice(&out3.stdout).expect("json 3");
    assert_eq!(v3["count"], 0);

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn complete_refuses_inside_job_worktree() {
    let root = temp_dir("wt");
    write_ics(&root, "t1.ics", "task-1", "Blocked in worktree");
    let out = bin()
        .args([
            "--json",
            "caldav",
            "complete",
            "--in-worktree",
            "--caldav-dir",
            root.to_str().unwrap(),
            "--uid",
            "task-1",
        ])
        .output()
        .expect("run worktree check");
    assert_eq!(out.status.code(), Some(1));
    let err_json: Value = serde_json::from_slice(&out.stderr).expect("stderr json");
    assert_eq!(err_json["error"]["code"], "in_job_worktree");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn refuses_path_traversal_uid_with_exit_1() {
    let root = temp_dir("traversal");
    let out = bin()
        .args([
            "--json",
            "caldav",
            "complete",
            "--caldav-dir",
            root.to_str().unwrap(),
            "--uid",
            "../escape",
        ])
        .output()
        .expect("run");
    assert_eq!(out.status.code(), Some(1));
    let err_json: Value = serde_json::from_slice(&out.stderr).expect("stderr json");
    assert_eq!(err_json["error"]["code"], "refused");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn rejects_missing_flags_and_invalid_role_with_exit_2() {
    for bad_args in [
        vec!["caldav"],
        vec!["caldav", "unknown"],
        vec!["caldav", "list"],
        vec!["caldav", "list", "--caldav-dir", "--json"],
        vec!["--role", "caldav", "list"],
        vec!["--role", "bogus", "caldav", "list", "--caldav-dir", "/tmp"],
        vec!["caldav", "complete", "--caldav-dir", "/tmp"],
    ] {
        let out = bin().args(&bad_args).output().expect("run bad args");
        assert_eq!(
            out.status.code(),
            Some(2),
            "expected exit 2 for {bad_args:?}"
        );
    }
}

#[test]
fn carbon_rejects_duplicate_flags_and_does_not_hijack_reports_project_flag() {
    let dup = bin()
        .args([
            "caldav",
            "list",
            "--caldav-dir",
            "/tmp/a",
            "--caldav-dir",
            "/tmp/b",
        ])
        .output()
        .unwrap();
    assert_eq!(dup.status.code(), Some(2));

    // `--project caldav sky` must NOT be hijacked by cli_caldav (`sky` rejects `--project` in cli.rs, not cli_caldav!).
    let non_caldav = bin().args(["--project", "caldav", "sky"]).output().unwrap();
    let stderr = String::from_utf8_lossy(&non_caldav.stderr);
    assert!(
        !stderr.contains("switchboard caldav:"),
        "cli_caldav must not hijack `--project caldav`: {stderr}"
    );
}
