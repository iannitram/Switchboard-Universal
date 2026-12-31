use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::{json, Value};

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn temp_file(name: &str, content: &Value) -> PathBuf {
    let id = COUNTER.fetch_add(1, Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!("switchboard_dashboard_cli_{id}_{name}"));
    fs::write(&path, serde_json::to_string_pretty(content).unwrap()).expect("write fixture");
    path
}

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_switchboard"))
}

fn all_ready_statuses() -> Value {
    json!([
        { "surface": "sky", "parity_verified": true, "age_minutes": 5, "blocking_gap": null },
        { "surface": "waiting", "parity_verified": true, "age_minutes": 10, "blocking_gap": null },
        { "surface": "reports", "parity_verified": true, "age_minutes": 15, "blocking_gap": null },
        { "surface": "budget", "parity_verified": true, "age_minutes": 20, "blocking_gap": null },
        { "surface": "loadout", "parity_verified": true, "age_minutes": 5, "blocking_gap": null },
        { "surface": "frontdoor", "parity_verified": true, "age_minutes": 2, "blocking_gap": null }
    ])
}

#[test]
fn dashboard_parity_ready_and_missing_exit_codes() {
    let ok_path = temp_file("statuses_ok.json", &all_ready_statuses());
    let out = bin()
        .args([
            "dashboard",
            "parity",
            "--machine",
            "strix-halo",
            "--statuses",
            ok_path.to_str().unwrap(),
            "--json",
        ])
        .output()
        .expect("run switchboard");
    assert_eq!(out.status.code(), Some(0));
    let parsed: Value = serde_json::from_slice(&out.stdout).expect("json report");
    assert_eq!(parsed["ready"], true);

    let stale_path = temp_file(
        "statuses_stale.json",
        &json!([
            { "surface": "sky", "parity_verified": true, "age_minutes": 120, "blocking_gap": null },
            { "surface": "waiting", "parity_verified": false, "age_minutes": 5, "blocking_gap": "lag" }
        ]),
    );
    let out_bad = bin()
        .args([
            "dashboard",
            "parity",
            "--machine",
            "strix-halo",
            "--statuses",
            stale_path.to_str().unwrap(),
            "--max-age",
            "60",
            "--json",
        ])
        .output()
        .expect("run switchboard");
    assert_eq!(out_bad.status.code(), Some(1));
    let parsed_bad: Value = serde_json::from_slice(&out_bad.stdout).expect("json report");
    assert_eq!(parsed_bad["ready"], false);
}

#[test]
fn dashboard_retire_check_gate_enforced() {
    let reports_ok = temp_file(
        "reports_ok.json",
        &json!([{
            "machine": "strix-halo",
            "max_age_minutes": 60,
            "ready": true,
            "missing_surfaces": [],
            "stale_surfaces": [],
            "gaps": []
        }]),
    );
    let approval_ok = temp_file(
        "approval_ok.json",
        &json!({ "approved_date": "2026-11-09", "confirmed_yes_again": true, "scope": { "machine_only": "strix-halo" } }),
    );
    let pass = bin()
        .args([
            "dashboard",
            "retire-check",
            "--reports",
            reports_ok.to_str().unwrap(),
            "--approval",
            approval_ok.to_str().unwrap(),
            "--machine",
            "strix-halo",
            "--json",
        ])
        .output()
        .expect("run retire-check");
    assert_eq!(pass.status.code(), Some(0));
    let pass_json: Value = serde_json::from_slice(&pass.stdout).expect("json ok");
    assert_eq!(pass_json["ok"], true);

    let approval_early = temp_file(
        "approval_early.json",
        &json!({ "approved_date": "2026-11-08", "confirmed_yes_again": true, "scope": { "machine_only": "strix-halo" } }),
    );
    let early = bin()
        .args([
            "dashboard",
            "retire-check",
            "--reports",
            reports_ok.to_str().unwrap(),
            "--approval",
            approval_early.to_str().unwrap(),
            "--machine",
            "strix-halo",
            "--json",
        ])
        .output()
        .expect("run retire-check early");
    assert_eq!(early.status.code(), Some(1));
    let early_json: Value = serde_json::from_slice(&early.stdout).expect("json err");
    assert_eq!(early_json["ok"], false);

    let no_approval = bin()
        .args([
            "dashboard",
            "retire-check",
            "--reports",
            reports_ok.to_str().unwrap(),
            "--machine",
            "strix-halo",
            "--json",
        ])
        .output()
        .expect("run retire-check missing approval");
    assert_eq!(no_approval.status.code(), Some(1));
}

#[test]
fn dashboard_usage_errors_exit_2() {
    let reports = temp_file("reports_dummy.json", &json!([]));
    let both = bin()
        .args([
            "dashboard",
            "retire-check",
            "--reports",
            reports.to_str().unwrap(),
            "--machine",
            "strix-halo",
            "--everywhere",
            "--json",
        ])
        .output()
        .expect("run both scope flags");
    assert_eq!(both.status.code(), Some(2));

    let bad_role = bin()
        .args([
            "--role",
            "not-a-role",
            "dashboard",
            "parity",
            "--machine",
            "strix-halo",
            "--statuses",
            reports.to_str().unwrap(),
            "--json",
        ])
        .output()
        .expect("run bad role");
    assert_eq!(bad_role.status.code(), Some(2));

    let empty_machine = bin()
        .args([
            "dashboard",
            "parity",
            "--machine=",
            "--statuses",
            reports.to_str().unwrap(),
            "--json",
        ])
        .output()
        .expect("run empty machine");
    assert_eq!(empty_machine.status.code(), Some(2));
}

#[test]
fn carbon_regression_missing_flag_value_not_swallowed_and_unrelated_cmd_untouched() {
    let statuses = temp_file("statuses_flag_test.json", &all_ready_statuses());
    let missing_machine = bin()
        .args([
            "dashboard",
            "parity",
            "--machine",
            "--statuses",
            statuses.to_str().unwrap(),
            "--json",
        ])
        .output()
        .expect("run missing machine val");
    assert_eq!(missing_machine.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&missing_machine.stderr);
    assert!(
        stderr.contains("--machine"),
        "expected --machine error, got {stderr}"
    );

    // Non-dashboard command with bad --role must be handled by cli::run (JSON on stdout, not intercepted).
    let non_dash = bin()
        .args(["--json", "--role", "not-a-role", "sky"])
        .output()
        .expect("run sky with bad role");
    assert_ne!(non_dash.status.code(), Some(0));
}
