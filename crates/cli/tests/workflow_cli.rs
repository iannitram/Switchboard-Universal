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

fn minimal_spec(id: &str) -> Value {
    json!({
        "id": id,
        "version": "1.0",
        "purpose": "test spec",
        "sources": [],
        "records": [],
        "states": [
            { "id": "idle", "meaning": "ready", "terminal": false },
            { "id": "done", "meaning": "complete", "terminal": true },
            { "id": "failed", "meaning": "failed", "terminal": false }
        ],
        "steps": [{
            "id": "step-1",
            "from_state": "idle",
            "to_state_ok": "done",
            "to_state_fail": "failed",
            "actor": "code",
            "origin": "test",
            "origin_note": "test",
            "inputs": [],
            "run": {
                "kind": "command",
                "command": "fleet.py check --json",
                "home": "pipeline",
                "exists": true,
                "task": "",
                "max_context_bytes": 1024
            },
            "outputs": [],
            "done_when": [{ "check": "exit 0", "exists": true }],
            "on_fail": { "retry": 0, "then": "fail", "escalate_via": "" }
        }],
        "scorers": [],
        "invariants": []
    })
}

#[test]
fn workflow_drive_unit_and_drive_bug_cli_faces() {
    let dir = temp_dir("sw-workflow-cli");
    let spec_path = dir.join("spec.json");
    let outcomes_path = dir.join("outcomes.json");
    let state_dir = dir.join("state");
    let data_dir = dir.join("data");
    fs::create_dir_all(&state_dir).unwrap();
    fs::create_dir_all(&data_dir).unwrap();

    write_json(&spec_path, &minimal_spec("roadmap-test"));
    write_json(
        &outcomes_path,
        &json!({ "step-1": { "code": 0, "json": {} } }),
    );

    // Dry-run leaves state_dir untouched.
    let dry_out = bin()
        .args([
            "workflow",
            "drive-unit",
            "--spec",
            spec_path.to_str().unwrap(),
            "--unit",
            "unit-a",
            "--state-dir",
            state_dir.to_str().unwrap(),
            "--data-dir",
            data_dir.to_str().unwrap(),
            "--outcomes",
            outcomes_path.to_str().unwrap(),
            "--dry-run",
            "--json",
        ])
        .output()
        .expect("run workflow drive-unit dry-run");
    assert_eq!(dry_out.status.code(), Some(0));
    let dv: Value = serde_json::from_slice(&dry_out.stdout).unwrap();
    assert_eq!(dv["outcome"], "done");
    assert_eq!(dv["state"], "done");
    assert_eq!(fs::read_dir(&state_dir).unwrap().count(), 0);

    // Live recorded run persists state_dir state file.
    let bug_out = bin()
        .args([
            "workflow",
            "drive-bug",
            "--spec",
            spec_path.to_str().unwrap(),
            "--unit",
            "bug-7",
            "--start-state",
            "idle",
            "--state-dir",
            state_dir.to_str().unwrap(),
            "--data-dir",
            data_dir.to_str().unwrap(),
            "--outcomes",
            outcomes_path.to_str().unwrap(),
            "--json",
        ])
        .output()
        .expect("run workflow drive-bug");
    assert_eq!(bug_out.status.code(), Some(0));
    let bv: Value = serde_json::from_slice(&bug_out.stdout).unwrap();
    assert_eq!(bv["outcome"], "done");
    assert!(fs::read_dir(&state_dir).unwrap().count() >= 1);

    // Non-dry-run refused inside a job worktree.
    let wt_dir = dir.join("jobs-wt").join("fleet-job-2");
    fs::create_dir_all(&wt_dir).unwrap();
    fs::write(wt_dir.join(".git"), "gitdir: /tmp/fleet-job-2\n").unwrap();
    let refused = bin()
        .current_dir(&wt_dir)
        .args([
            "workflow",
            "drive-unit",
            "--spec",
            spec_path.to_str().unwrap(),
            "--unit",
            "unit-b",
            "--state-dir",
            state_dir.to_str().unwrap(),
            "--data-dir",
            data_dir.to_str().unwrap(),
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(refused.status.code(), Some(1));
    let rv: Value = serde_json::from_slice(&refused.stdout).unwrap();
    assert_eq!(rv["error"]["code"], "in_job_worktree");
    let _ = fs::remove_dir_all(&dir);
}
