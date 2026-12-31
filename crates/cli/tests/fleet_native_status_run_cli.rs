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
fn fleet_native_status_detects_healthy_and_stale_jobs() {
    let dir = temp_dir("sw-fn-status");
    let ledger_dir = dir.join("ledger");
    fs::create_dir_all(&ledger_dir).unwrap();
    let line1 = r#"{"event":"start","id":"org/a#1","repo":"org/a","kind":"build","lane":"qwen","model":"qwen3","at":100}"#;
    let line2 = r#"{"event":"start","id":"org/a#2","repo":"org/a","kind":"build","lane":"gemini","model":"helium","at":4900}"#;
    let ledger_body = format!("{line1}\n{line2}\n");
    fs::write(ledger_dir.join("worker-a.jsonl"), ledger_body).unwrap();

    let out = bin()
        .args([
            "fleet-native",
            "status",
            "--state-dir",
            dir.to_str().unwrap(),
            "--now",
            "5000",
            "--stale-after",
            "3600",
            "--json",
        ])
        .output()
        .expect("run fleet-native status");
    assert_eq!(out.status.code(), Some(0));
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["active_jobs"].as_array().map(Vec::len), Some(2));
    assert_eq!(v["stale_count"], 1);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn fleet_native_run_lane_honours_picked_lane_and_brakes_with_exit_75() {
    let dir = temp_dir("sw-fn-run-lane");
    let actions_path = dir.join("actions.json");
    let job_path = dir.join("job.json");
    let pools_path = dir.join("pools.json");
    let readings_ok_path = dir.join("readings_ok.json");
    let readings_brake_path = dir.join("readings_brake.json");

    write_json(
        &actions_path,
        &json!({
            "build-easy": {
                "label": "Build Easy",
                "needs": ["cargo"],
                "request": false,
                "first": ["qwen", "gemini"],
                "writes": true,
                "ok": {
                    "qwen": { "model": "qwen3-coder" },
                    "gemini": { "model": "gemini-helium" }
                }
            }
        }),
    );
    write_json(
        &job_path,
        &json!({
            "id": "org/alpha#7",
            "kind": "build-easy",
            "repo": "org/alpha",
            "needs": ["cargo"],
            "never_on": ["origin-box"],
            "not_on": []
        }),
    );
    write_json(
        &pools_path,
        &json!([{
            "pool": "gemini",
            "window_seconds": 10000,
            "window_end": 10000,
            "stale_limit_min": 120
        }]),
    );
    write_json(
        &readings_ok_path,
        &json!({ "gemini": { "pct": 15.0, "reading_age_min": 5, "source": "probe" } }),
    );
    write_json(
        &readings_brake_path,
        &json!({ "gemini": { "pct": 95.0, "reading_age_min": 5, "source": "probe" } }),
    );

    let ok_out = bin()
        .args([
            "fleet-native",
            "run-lane",
            "--machine",
            "worker-a",
            "--actions",
            actions_path.to_str().unwrap(),
            "--job",
            job_path.to_str().unwrap(),
            "--need",
            "cargo",
            "--allow-lane",
            "qwen",
            "--allow-lane",
            "gemini",
            "--picked-lane",
            "gemini",
            "--picked-model",
            "gemini-helium",
            "--pools",
            pools_path.to_str().unwrap(),
            "--readings",
            readings_ok_path.to_str().unwrap(),
            "--now",
            "5000",
            "--json",
        ])
        .output()
        .expect("run-lane honoured");
    assert_eq!(ok_out.status.code(), Some(0));
    let ok_v: Value = serde_json::from_slice(&ok_out.stdout).unwrap();
    assert_eq!(ok_v["status"], "honoured_picked");
    assert_eq!(ok_v["lane"], "gemini");

    let brake_out = bin()
        .args([
            "fleet-native",
            "run-lane",
            "--machine",
            "worker-a",
            "--actions",
            actions_path.to_str().unwrap(),
            "--job",
            job_path.to_str().unwrap(),
            "--need",
            "cargo",
            "--allow-lane",
            "qwen",
            "--allow-lane",
            "gemini",
            "--picked-lane",
            "gemini",
            "--picked-model",
            "gemini-helium",
            "--pools",
            pools_path.to_str().unwrap(),
            "--readings",
            readings_brake_path.to_str().unwrap(),
            "--now",
            "5000",
            "--json",
        ])
        .output()
        .expect("run-lane braked");
    assert_eq!(brake_out.status.code(), Some(75));

    // Half-specified picked flags must exit 2.
    let bad_flags = bin()
        .args([
            "fleet-native",
            "run-lane",
            "--machine",
            "worker-a",
            "--actions",
            actions_path.to_str().unwrap(),
            "--job",
            job_path.to_str().unwrap(),
            "--picked-lane",
            "gemini",
        ])
        .output()
        .unwrap();
    assert_eq!(bad_flags.status.code(), Some(2));
    let _ = fs::remove_dir_all(&dir);
}
