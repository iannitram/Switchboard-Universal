use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::{json, Value};

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn temp_dir(prefix: &str) -> PathBuf {
    let id = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "switchboard-relay-cli-{prefix}-{}-{id}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_switchboard"))
}

fn sample_actions() -> Value {
    json!({
        "code": {
            "label": "Code",
            "needs": ["rust"],
            "first": ["local-qwen"],
            "ok": {
                "local-qwen": { "model": "qwen-coder" }
            }
        },
        "gpu": {
            "label": "GPU",
            "needs": ["cuda"],
            "first": ["local-qwen"],
            "ok": {
                "local-qwen": { "model": "qwen-coder" }
            }
        }
    })
}

#[test]
fn ping_check_accepts_valid_fresh_ping() {
    let dir = temp_dir("ping-ok");
    let ping_path = dir.join("ping.json");
    let ping = json!({
        "sender": "mac-mini",
        "sent_at": 1_700_000_100,
        "nonce": "nonce-abc-1"
    });
    fs::write(&ping_path, serde_json::to_string(&ping).unwrap()).unwrap();

    let out = bin()
        .args([
            "relay",
            "ping-check",
            ping_path.to_str().unwrap(),
            "--now",
            "1700000120",
            "--max-skew",
            "60",
            "--json",
        ])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let parsed: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(parsed["ok"], true);
    assert_eq!(parsed["sender"], "mac-mini");
    assert_eq!(parsed["nonce"], "nonce-abc-1");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn ping_check_rejects_command_bearing_ping() {
    let dir = temp_dir("ping-cmd");
    let ping_path = dir.join("ping.json");
    let ping = json!({
        "sender": "mac-mini",
        "sent_at": 1_700_000_100,
        "nonce": "nonce-bad",
        "command": "rm -rf /"
    });
    fs::write(&ping_path, serde_json::to_string(&ping).unwrap()).unwrap();

    let out = bin()
        .args(["relay", "ping-check", ping_path.to_str().unwrap(), "--json"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        serde_json::from_slice::<Value>(&out.stdout).unwrap()["ok"],
        false
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn ping_check_rejects_stale_skew() {
    let dir = temp_dir("ping-skew");
    let ping_path = dir.join("ping.json");
    let ping = json!({
        "sender": "mac-mini",
        "sent_at": 1_700_000_000,
        "nonce": "nonce-skew"
    });
    fs::write(&ping_path, serde_json::to_string(&ping).unwrap()).unwrap();

    let out = bin()
        .args([
            "relay",
            "ping-check",
            ping_path.to_str().unwrap(),
            "--now",
            "1700001000",
            "--max-skew",
            "300",
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn pull_dry_runs_valid_job_and_skips_disallowed_ones() {
    let dir = temp_dir("pull-dry");
    let actions_path = dir.join("actions.json");
    let jobs_path = dir.join("jobs.json");
    fs::write(
        &actions_path,
        serde_json::to_string(&sample_actions()).unwrap(),
    )
    .unwrap();

    let jobs = json!([
        { "id": "job-ok", "kind": "code", "repo": "org/alpha", "needs": ["rust"], "never_on": [] },
        { "id": "job-never", "kind": "code", "repo": "org/alpha", "needs": [], "never_on": ["Z13"] },
        { "id": "job-needs", "kind": "gpu", "repo": "org/alpha", "needs": ["cuda"], "never_on": [] },
        { "id": "job-shell", "kind": "code", "repo": "org/alpha", "needs": [], "never_on": [], "raw_shell": "sh -c echo hi" }
    ]);
    fs::write(&jobs_path, serde_json::to_string(&jobs).unwrap()).unwrap();

    let out = bin()
        .args([
            "relay",
            "pull-dry",
            "--machine",
            "strix-halo",
            "--actions",
            actions_path.to_str().unwrap(),
            "--jobs",
            jobs_path.to_str().unwrap(),
            "--need",
            "rust",
            "--json",
        ])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let parsed: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(parsed["machine"], "strix-halo");
    let decisions = parsed["decisions"].as_array().unwrap();
    assert_eq!(decisions.len(), 4);
    assert_eq!(decisions[0]["executed"]["job_id"], "job-ok");
    assert_eq!(
        decisions[1]["skipped_excluded_machine"]["job_id"],
        "job-never"
    );
    assert_eq!(decisions[2]["skipped_unmet_needs"]["job_id"], "job-needs");
    assert_eq!(decisions[3]["rejected_raw_shell"]["job_id"], "job-shell");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn relay_usage_errors_exit_2() {
    assert_eq!(
        bin().args(["relay"]).output().unwrap().status.code(),
        Some(2)
    );
    assert_eq!(
        bin()
            .args(["relay", "ping-check", "--unknown"])
            .output()
            .unwrap()
            .status
            .code(),
        Some(2)
    );
    assert_eq!(
        bin()
            .args(["relay", "pull-dry", "--machine", "strix-halo"])
            .output()
            .unwrap()
            .status
            .code(),
        Some(2)
    );
    assert_eq!(
        bin()
            .args(["--role", "bogus", "relay", "pull-dry"])
            .output()
            .unwrap()
            .status
            .code(),
        Some(2)
    );
    assert_eq!(
        bin()
            .args(["relay", "ping-check", "ping.json", "--max-skew", "60"])
            .output()
            .unwrap()
            .status
            .code(),
        Some(2)
    );
    assert_eq!(
        bin()
            .args(["relay", "pull-dry", "--machine="])
            .output()
            .unwrap()
            .status
            .code(),
        Some(2)
    );
}
