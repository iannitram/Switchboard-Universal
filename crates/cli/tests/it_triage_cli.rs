use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::{json, Value};

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn temp_dir(prefix: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("{prefix}-{}-{n}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_switchboard"))
}

fn write_json(path: &Path, value: &Value) {
    fs::write(path, serde_json::to_string_pretty(value).unwrap()).unwrap();
}

#[test]
fn it_triage_plan_and_sync_waiting_cli_faces() {
    let dir = temp_dir("sw-it-triage-cli");
    let err_path = dir.join("errors.json");
    let snap_path = dir.join("snaps.json");
    let cand_path = dir.join("candidates.json");
    let data_dir = dir.join("data");
    fs::create_dir_all(&data_dir).unwrap();

    write_json(
        &err_path,
        &json!([{
            "at": 1700000000,
            "command": ["fleet.py", "budget"],
            "exit_code": 1,
            "stderr": "timeout",
            "reason": { "kind": "exit" },
            "message": "fleet failed"
        }]),
    );
    write_json(
        &snap_path,
        &json!([{
            "repo": "org/pipeline",
            "read_at": 100,
            "archived": false,
            "issues": [{
                "number": 77,
                "title": "IT: fleet.py budget: timeout",
                "state": "open",
                "labels": ["it"],
                "milestone": null,
                "body": "",
                "closed_by_pr": null
            }],
            "pulls": [],
            "milestones": [],
            "labels": []
        }]),
    );

    let plan_out = bin()
        .args([
            "it-triage",
            "plan",
            "--errors",
            err_path.to_str().unwrap(),
            "--snapshots",
            snap_path.to_str().unwrap(),
            "--machine",
            "Z13",
            "--json",
        ])
        .output()
        .expect("run it-triage plan");
    assert_eq!(plan_out.status.code(), Some(0));
    let pv: Value = serde_json::from_slice(&plan_out.stdout).unwrap();
    assert_eq!(pv["canonical_origin"], "strix-halo");
    assert_eq!(pv["legacy_triage_jobs"][0]["ticket"], 77);
    assert_eq!(pv["native_triage_jobs"][0]["never_on"][0], "strix-halo");

    write_json(
        &cand_path,
        &json!([{
            "signature_key": "it-fleet-0123456789abcdef",
            "repo": "org/pipeline",
            "issue_number": 77,
            "title": "IT: fleet.py budget: timeout",
            "origin_machine": "strix-halo",
            "failed_attempts": 0
        }]),
    );

    let dry_out = bin()
        .args([
            "it-triage",
            "sync-waiting",
            "--data-dir",
            data_dir.to_str().unwrap(),
            "--candidates",
            cand_path.to_str().unwrap(),
            "--machine",
            "strix-halo",
            "--dry-run",
            "--json",
        ])
        .output()
        .expect("run it-triage sync-waiting dry");
    assert_eq!(dry_out.status.code(), Some(0));
    let dv: Value = serde_json::from_slice(&dry_out.stdout).unwrap();
    assert_eq!(dv["escalated"].as_array().map(Vec::len), Some(1));
    assert!(!data_dir.join("waiting").join("local.json").exists());

    // Worktree guard refuses non-dry-run inside a fleet job worktree.
    let wt_dir = dir.join("jobs-wt").join("fleet-job-1");
    fs::create_dir_all(&wt_dir).unwrap();
    fs::write(wt_dir.join(".git"), "gitdir: /tmp/fleet-job-1\n").unwrap();
    let refused = bin()
        .current_dir(&wt_dir)
        .args([
            "it-triage",
            "sync-waiting",
            "--data-dir",
            data_dir.to_str().unwrap(),
            "--candidates",
            cand_path.to_str().unwrap(),
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(refused.status.code(), Some(1));
    let rv: Value = serde_json::from_slice(&refused.stdout).unwrap();
    assert_eq!(rv["error"]["code"], "in_job_worktree");
    let _ = fs::remove_dir_all(&dir);
}
