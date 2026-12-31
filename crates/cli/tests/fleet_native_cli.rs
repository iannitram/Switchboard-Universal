use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::{json, Value};

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn temp_dir(prefix: &str) -> PathBuf {
    let id = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "switchboard-fleet-native-cli-{prefix}-{}-{id}",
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

fn write_budget_fixtures(dir: &Path, pct: f64) -> (PathBuf, PathBuf) {
    let pools_path = dir.join("pools.json");
    let readings_path = dir.join("readings.json");
    let pools = json!([{
        "pool": "claude",
        "window_seconds": 604800,
        "window_end": 1_700_604_800,
        "stale_limit_min": 60,
        "burn_down_until": null,
        "burn_cap_pct": null
    }]);
    let readings = json!({
        "claude": { "pct": pct, "reading_age_min": 5, "source": "probe", "pct_5h": null, "pace_5h": null }
    });
    fs::write(&pools_path, serde_json::to_string(&pools).unwrap()).unwrap();
    fs::write(&readings_path, serde_json::to_string(&readings).unwrap()).unwrap();
    (pools_path, readings_path)
}

#[test]
fn budget_outputs_pool_verdicts_json() {
    let dir = temp_dir("budget");
    let (pools, readings) = write_budget_fixtures(&dir, 40.0);
    let out = bin()
        .args([
            "fleet-native",
            "budget",
            "--config",
            pools.to_str().unwrap(),
            "--readings",
            readings.to_str().unwrap(),
            "--now",
            "1700302400",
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
    assert!(parsed["claude"]["verdict"].is_string());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn allow_exits_0_under_pace_and_75_when_braked() {
    let dir = temp_dir("allow");
    let (p_ok, r_ok) = write_budget_fixtures(&dir, 30.0);
    let out_ok = bin()
        .args([
            "fleet-native",
            "allow",
            "--config",
            p_ok.to_str().unwrap(),
            "--readings",
            r_ok.to_str().unwrap(),
            "--pool",
            "claude",
            "--now",
            "1700302400",
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(out_ok.status.code(), Some(0));
    assert!(serde_json::from_slice::<Value>(&out_ok.stdout).unwrap()["verdict"].is_string());

    let (p_hi, r_hi) = write_budget_fixtures(&dir, 95.0);
    let out_brake = bin()
        .args([
            "fleet-native",
            "allow",
            "--config",
            p_hi.to_str().unwrap(),
            "--readings",
            r_hi.to_str().unwrap(),
            "--pool",
            "claude",
            "--now",
            "1700302400",
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(out_brake.status.code(), Some(75));
    assert!(serde_json::from_slice::<Value>(&out_brake.stdout).unwrap()["verdict"].is_string());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn pick_returns_expected_exit_codes_0_3_4_5_with_json_stdout() {
    let dir = temp_dir("pick");
    let actions_path = dir.join("actions.json");
    fs::write(
        &actions_path,
        serde_json::to_string(&sample_actions()).unwrap(),
    )
    .unwrap();

    let jobs_pick = dir.join("jobs_pick.json");
    fs::write(
        &jobs_pick,
        serde_json::to_string(&json!([
            { "id": "job-never-z13", "kind": "code", "repo": "org/alpha", "needs": [], "never_on": ["Z13"], "not_on": [] },
            { "id": "job-ready", "kind": "code", "repo": "org/alpha", "needs": ["rust"], "never_on": [], "not_on": [] }
        ]))
        .unwrap(),
    )
    .unwrap();

    let out_0 = bin()
        .args([
            "fleet-native",
            "pick",
            "--machine",
            "strix-halo",
            "--actions",
            actions_path.to_str().unwrap(),
            "--jobs",
            jobs_pick.to_str().unwrap(),
            "--allow-lane",
            "local-qwen",
            "--need",
            "rust",
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(
        out_0.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&out_0.stderr)
    );
    let j0: Value = serde_json::from_slice(&out_0.stdout).unwrap();
    assert_eq!(j0["status"], "picked");
    assert_eq!(j0["job_id"], "job-ready");

    let out_3 = bin()
        .args([
            "fleet-native",
            "pick",
            "--machine",
            "strix-halo",
            "--actions",
            actions_path.to_str().unwrap(),
            "--jobs",
            jobs_pick.to_str().unwrap(),
            "--need",
            "rust",
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(out_3.status.code(), Some(3));
    assert_eq!(
        serde_json::from_slice::<Value>(&out_3.stdout).unwrap()["status"],
        "no_budget"
    );

    let jobs_empty = dir.join("jobs_empty.json");
    fs::write(&jobs_empty, "[]").unwrap();
    let out_4 = bin()
        .args([
            "fleet-native",
            "pick",
            "--machine",
            "strix-halo",
            "--actions",
            actions_path.to_str().unwrap(),
            "--jobs",
            jobs_empty.to_str().unwrap(),
            "--allow-lane",
            "local-qwen",
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(out_4.status.code(), Some(4));
    assert_eq!(
        serde_json::from_slice::<Value>(&out_4.stdout).unwrap()["status"],
        "empty_queue"
    );

    let jobs_unmet = dir.join("jobs_unmet.json");
    fs::write(
        &jobs_unmet,
        serde_json::to_string(&json!([
            { "id": "job-gpu", "kind": "gpu", "repo": "org/alpha", "needs": ["cuda"], "never_on": [], "not_on": [] }
        ]))
        .unwrap(),
    )
    .unwrap();
    let out_5 = bin()
        .args([
            "fleet-native",
            "pick",
            "--machine",
            "strix-halo",
            "--actions",
            actions_path.to_str().unwrap(),
            "--jobs",
            jobs_unmet.to_str().unwrap(),
            "--allow-lane",
            "local-qwen",
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(out_5.status.code(), Some(5));
    assert_eq!(
        serde_json::from_slice::<Value>(&out_5.stdout).unwrap()["status"],
        "unmet_needs"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn classify_maps_done_card_outcomes_to_expected_classes() {
    let out_clean = bin()
        .args(["fleet-native", "classify", "--outcome", "pass", "--json"])
        .output()
        .unwrap();
    assert_eq!(out_clean.status.code(), Some(0));
    assert_eq!(
        serde_json::from_slice::<Value>(&out_clean.stdout).unwrap()["class"],
        "clean_pass"
    );

    let out_fleet = bin()
        .args([
            "fleet-native",
            "classify",
            "--outcome",
            "fail",
            "--failure-mode",
            "rate_limit",
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(&out_fleet.stdout).unwrap()["class"],
        "fleet_error"
    );

    let out_code = bin()
        .args([
            "fleet-native",
            "classify",
            "--outcome",
            "fail",
            "--failure-mode",
            "test_failure",
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(&out_code.stdout).unwrap()["class"],
        "coding_failure"
    );
}

#[test]
fn usage_errors_exit_2() {
    assert_eq!(
        bin().args(["fleet-native"]).output().unwrap().status.code(),
        Some(2)
    );
    assert_eq!(
        bin()
            .args(["fleet-native", "budget", "--bogus"])
            .output()
            .unwrap()
            .status
            .code(),
        Some(2)
    );
    assert_eq!(
        bin()
            .args(["fleet-native", "allow", "--pool", "claude"])
            .output()
            .unwrap()
            .status
            .code(),
        Some(2)
    );
    assert_eq!(
        bin()
            .args(["fleet-native", "classify"])
            .output()
            .unwrap()
            .status
            .code(),
        Some(2)
    );
    assert_eq!(
        bin()
            .args([
                "--role",
                "bogus",
                "fleet-native",
                "classify",
                "--outcome",
                "pass"
            ])
            .output()
            .unwrap()
            .status
            .code(),
        Some(2)
    );
}
