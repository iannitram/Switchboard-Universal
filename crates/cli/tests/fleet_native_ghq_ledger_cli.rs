use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

fn temp_dir(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock after epoch")
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("switchboard_cli_test_{tag}_{nanos}"));
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn switchboard_cmd() -> Command {
    Command::new(env!("CARGO_BIN_EXE_switchboard"))
}

#[test]
fn ghq_enqueue_idempotency_and_claim_timing() {
    let dir = temp_dir("ghq");
    let state_dir = dir.join("state");
    let payload_path = dir.join("payload.json");
    fs::write(
        &payload_path,
        serde_json::to_string(&json!({ "title": "IT: disk full" })).expect("serialize payload"),
    )
    .expect("write payload");

    let out1 = switchboard_cmd()
        .args([
            "fleet-native",
            "ghq-enqueue",
            "--state-dir",
            state_dir.to_str().expect("utf8 path"),
            "--key",
            "it-sig-1",
            "--kind=issue",
            "--repo",
            "org/alpha",
            "--payload",
            payload_path.to_str().expect("utf8 path"),
            "--now",
            "1000",
            "--spacing",
            "60",
            "--json",
        ])
        .output()
        .expect("run ghq-enqueue 1");
    assert_eq!(out1.status.code(), Some(0));
    let v1: Value = serde_json::from_slice(&out1.stdout).expect("parse json 1");
    assert_eq!(v1["enqueued"], json!(true));
    assert_eq!(v1["key"], json!("it-sig-1"));
    assert_eq!(v1["repo"], json!("org/alpha"));

    let out2 = switchboard_cmd()
        .args([
            "fleet-native",
            "ghq-enqueue",
            "--state-dir",
            state_dir.to_str().expect("utf8 path"),
            "--key",
            "it-sig-1",
            "--kind",
            "issue",
            "--repo",
            "org/alpha",
            "--payload",
            payload_path.to_str().expect("utf8 path"),
            "--now",
            "1010",
            "--spacing",
            "60",
            "--json",
        ])
        .output()
        .expect("run ghq-enqueue 2");
    assert_eq!(out2.status.code(), Some(0));
    let v2: Value = serde_json::from_slice(&out2.stdout).expect("parse json 2");
    assert_eq!(v2["enqueued"], json!(false));

    let out3 = switchboard_cmd()
        .args([
            "fleet-native",
            "ghq-enqueue",
            "--state-dir",
            state_dir.to_str().expect("utf8 path"),
            "--key",
            "it-sig-2",
            "--kind",
            "comment",
            "--repo",
            "org/alpha",
            "--payload",
            payload_path.to_str().expect("utf8 path"),
            "--now",
            "1010",
            "--spacing",
            "60",
            "--json",
        ])
        .output()
        .expect("run ghq-enqueue 3");
    assert_eq!(out3.status.code(), Some(0));

    let claim_early = switchboard_cmd()
        .args([
            "fleet-native",
            "ghq-claim",
            "--state-dir",
            state_dir.to_str().expect("utf8 path"),
            "--now",
            "995",
            "--json",
        ])
        .output()
        .expect("run ghq-claim before due");
    assert_eq!(claim_early.status.code(), Some(0));
    let c_early: Value = serde_json::from_slice(&claim_early.stdout).expect("parse early claim");
    assert!(c_early["claimed"].is_null());

    let claim_due = switchboard_cmd()
        .args([
            "fleet-native",
            "ghq-claim",
            "--state-dir",
            state_dir.to_str().expect("utf8 path"),
            "--now",
            "1005",
            "--json",
        ])
        .output()
        .expect("run ghq-claim due");
    assert_eq!(claim_due.status.code(), Some(0));
    let c_due: Value = serde_json::from_slice(&claim_due.stdout).expect("parse due claim");
    assert_eq!(c_due["claimed"]["key"], json!("it-sig-1"));

    let queue_raw =
        fs::read_to_string(state_dir.join("ghq").join("queue.json")).expect("read queue.json");
    let queue_json: Value = serde_json::from_str(&queue_raw).expect("parse queue.json");
    let pending = queue_json["pending"].as_array().expect("pending array");
    assert_eq!(pending.len(), 2);
    assert_eq!(pending[1]["key"], json!("it-sig-2"));
    assert_eq!(pending[1]["next_attempt_at"], json!(1060));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn card_record_writes_done_card_and_ledger_jsonl() {
    let dir = temp_dir("card_record");
    let state_dir = dir.join("state");
    let card_path = dir.join("card.json");
    let card = json!({
        "id": "org/alpha#42",
        "repo": "org/alpha",
        "title": "Native CLI test",
        "kind": "star",
        "lane": "local",
        "model": "qwen",
        "outcome": "pass",
        "failure_class": "clean_pass",
        "checks": [{ "name": "cargo test", "status": "pass" }],
        "tokens_in": 400,
        "tokens_out": 100,
        "cost_usd": 0.0,
        "seconds": 15.0,
        "finished_at": 1735600500
    });
    fs::write(
        &card_path,
        serde_json::to_string(&card).expect("serialize card"),
    )
    .expect("write card");

    let out = switchboard_cmd()
        .args([
            "fleet-native",
            "card-record",
            "--state-dir",
            state_dir.to_str().expect("utf8 path"),
            "--machine",
            "Z13",
            "--card",
            card_path.to_str().expect("utf8 path"),
            "--json",
        ])
        .output()
        .expect("run card-record");
    assert_eq!(out.status.code(), Some(0));
    let body: Value = serde_json::from_slice(&out.stdout).expect("parse card-record json");
    assert_eq!(body["ok"], json!(true));
    assert_eq!(body["id"], json!("org/alpha#42"));

    let done_card_file = state_dir
        .join("jobs")
        .join("done")
        .join("org%2Falpha%2342.json");
    let ledger_file = state_dir.join("ledger").join("strix-halo.jsonl");
    assert!(done_card_file.exists(), "done card file should exist");
    assert!(ledger_file.exists(), "ledger jsonl file should exist");

    let ledger_text = fs::read_to_string(&ledger_file).expect("read ledger");
    assert!(ledger_text.contains("\"event\":\"end\""));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn usage_errors_exit_with_code_2() {
    let empty_flag = switchboard_cmd()
        .args([
            "fleet-native",
            "ghq-claim",
            "--state-dir=",
            "--now",
            "1000",
            "--json",
        ])
        .output()
        .expect("run empty flag");
    assert_eq!(empty_flag.status.code(), Some(2));

    let bad_role = switchboard_cmd()
        .args([
            "fleet-native",
            "ghq-claim",
            "--state-dir",
            "/tmp/sb",
            "--now",
            "1000",
            "--role",
            "not-a-role",
            "--json",
        ])
        .output()
        .expect("run bad role");
    assert_eq!(bad_role.status.code(), Some(2));

    let unknown_sub = switchboard_cmd()
        .args(["fleet-native", "does-not-exist", "--json"])
        .output()
        .expect("run unknown subcommand");
    assert_eq!(unknown_sub.status.code(), Some(2));
}

#[test]
fn carbon_regression_spacing_zero_exits_2_and_signed_now_parses() {
    let dir = temp_dir("carbon_cli");
    let state_dir = dir.join("state");
    let payload_path = dir.join("payload.json");
    fs::write(&payload_path, "{}").expect("write payload");

    let zero_spacing = switchboard_cmd()
        .args([
            "fleet-native",
            "ghq-enqueue",
            "--state-dir",
            state_dir.to_str().unwrap(),
            "--key",
            "k1",
            "--kind",
            "issue",
            "--repo",
            "org/alpha",
            "--payload",
            payload_path.to_str().unwrap(),
            "--now",
            "1000",
            "--spacing",
            "0",
            "--json",
        ])
        .output()
        .expect("run zero spacing");
    assert_eq!(zero_spacing.status.code(), Some(2));

    let neg_now = switchboard_cmd()
        .args([
            "fleet-native",
            "ghq-claim",
            "--state-dir",
            state_dir.to_str().unwrap(),
            "--now",
            "-5",
            "--json",
        ])
        .output()
        .expect("run signed --now -5");
    assert_eq!(neg_now.status.code(), Some(0));
    let _ = fs::remove_dir_all(&dir);
}
