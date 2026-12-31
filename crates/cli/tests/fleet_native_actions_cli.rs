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
    let dir = std::env::temp_dir().join(format!("switchboard_actions_cli_{tag}_{nanos}"));
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn switchboard_cmd() -> Command {
    Command::new(env!("CARGO_BIN_EXE_switchboard"))
}

fn write_pipeline_fixture(dir: &std::path::Path) -> PathBuf {
    let fleet_dir = dir.join("tools").join("fleet");
    fs::create_dir_all(&fleet_dir).expect("create fleet dir");
    let actions = json!({
        "quick-lookup": {
            "label": "Quick lookup",
            "needs": ["web"],
            "request": true,
            "first": ["gemini", "qwen"],
            "ok": {
                "gemini": { "model": "gemini-2.5-flash" },
                "qwen": true
            }
        },
        "code-fix": {
            "label": "Code fix",
            "needs": ["code"],
            "request": false,
            "first": ["codex", "claude"],
            "ok": {
                "codex": { "model": "gpt-5-codex" },
                "claude": "sonnet"
            }
        }
    });
    let config = json!({
        "machines": {
            "machine-a": {
                "qwen_model": "qwen3-27b",
                "qwen_context_window": 65536
            },
            "deck-a": {
                "qwen_model": "qwen3-4b",
                "context_window": 16384
            }
        },
        "claudeapi_models": {
            "sonnet": "claude-sonnet-4"
        },
        "context_windows": {
            "default": 32768,
            "services": {
                "qwen": 24576,
                "gemini": 131072
            }
        }
    });
    fs::write(
        fleet_dir.join("actions.json"),
        serde_json::to_string_pretty(&actions).expect("serialize actions"),
    )
    .expect("write actions.json");
    let config_path = fleet_dir.join("config.json");
    fs::write(
        &config_path,
        serde_json::to_string_pretty(&config).expect("serialize config"),
    )
    .expect("write config.json");
    config_path
}

#[test]
fn actions_json_and_text_summarize_pipeline_root() {
    let dir = temp_dir("actions_ok");
    write_pipeline_fixture(&dir);

    let out_json = switchboard_cmd()
        .args([
            "fleet-native",
            "actions",
            "--pipeline",
            dir.to_str().expect("utf8"),
            "--machine",
            "machine-a",
            "--json",
        ])
        .output()
        .expect("run actions json");
    assert_eq!(out_json.status.code(), Some(0));
    let v: Value = serde_json::from_slice(&out_json.stdout).expect("parse json");
    assert_eq!(v["ok"], json!(true));
    assert_eq!(v["canonical_machine"], json!("machine-a"));
    assert_eq!(v["default_window"], json!(32768));
    assert_eq!(v["service_windows"]["qwen"], json!(24576));
    assert_eq!(v["machine_windows"]["machine-a"], json!(65536));
    assert_eq!(v["services"], json!(["claude", "codex", "gemini", "qwen"]));
    assert_eq!(v["models_configured"], json!(2));

    let out_text = switchboard_cmd()
        .args([
            "fleet-native",
            "actions",
            &format!("--pipeline={}", dir.to_str().expect("utf8")),
        ])
        .output()
        .expect("run actions text");
    assert_eq!(out_text.status.code(), Some(0));
    let text = String::from_utf8_lossy(&out_text.stdout);
    assert!(text.contains("default_window=32768"), "stdout was: {text}");
    assert!(
        text.contains("services=claude,codex,gemini,qwen"),
        "stdout was: {text}"
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn window_json_respects_qwen_machine_override_and_service_default() {
    let dir = temp_dir("window_ok");
    let config_path = write_pipeline_fixture(&dir);

    let out_override = switchboard_cmd()
        .args([
            "fleet-native",
            "window",
            "--config",
            config_path.to_str().expect("utf8"),
            "--service",
            "qwen",
            "--machine=machine-a",
            "--json",
        ])
        .output()
        .expect("run window override");
    assert_eq!(out_override.status.code(), Some(0));
    let v1: Value = serde_json::from_slice(&out_override.stdout).expect("parse override");
    assert_eq!(v1["ok"], json!(true));
    assert_eq!(v1["service"], json!("qwen"));
    assert_eq!(v1["machine"], json!("machine-a"));
    assert_eq!(v1["window_tokens"], json!(65536));

    let out_svc_default = switchboard_cmd()
        .args([
            "fleet-native",
            "window",
            "--config",
            config_path.to_str().expect("utf8"),
            "--service=qwen",
            "--machine",
            "unknown-box",
            "--json",
        ])
        .output()
        .expect("run window service default");
    assert_eq!(out_svc_default.status.code(), Some(0));
    let v2: Value = serde_json::from_slice(&out_svc_default.stdout).expect("parse svc default");
    assert_eq!(v2["window_tokens"], json!(24576));

    let out_global_default = switchboard_cmd()
        .args([
            "fleet-native",
            "window",
            "--config",
            config_path.to_str().expect("utf8"),
            "--service",
            "claude",
        ])
        .output()
        .expect("run window text");
    assert_eq!(out_global_default.status.code(), Some(0));
    let text = String::from_utf8_lossy(&out_global_default.stdout);
    assert!(
        text.contains("service=claude") && text.contains("window_tokens=32768"),
        "stdout was: {text}"
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn missing_and_duplicate_flags_exit_with_code_2() {
    let missing_pipeline = switchboard_cmd()
        .args(["fleet-native", "actions", "--json"])
        .output()
        .expect("run missing pipeline");
    assert_eq!(missing_pipeline.status.code(), Some(2));

    let dup_pipeline = switchboard_cmd()
        .args([
            "fleet-native",
            "actions",
            "--pipeline",
            "/tmp/a",
            "--pipeline=/tmp/b",
            "--json",
        ])
        .output()
        .expect("run dup pipeline");
    assert_eq!(dup_pipeline.status.code(), Some(2));

    let dup_machine = switchboard_cmd()
        .args([
            "fleet-native",
            "actions",
            "--pipeline",
            "/tmp/a",
            "--machine",
            "machine-a",
            "--machine=deck-a",
            "--json",
        ])
        .output()
        .expect("run dup machine");
    assert_eq!(dup_machine.status.code(), Some(2));

    let missing_service = switchboard_cmd()
        .args([
            "fleet-native",
            "window",
            "--config",
            "/tmp/c.json",
            "--json",
        ])
        .output()
        .expect("run missing service");
    assert_eq!(missing_service.status.code(), Some(2));

    let dup_service = switchboard_cmd()
        .args([
            "fleet-native",
            "window",
            "--config",
            "/tmp/c.json",
            "--service",
            "qwen",
            "--service=gemini",
            "--json",
        ])
        .output()
        .expect("run dup service");
    assert_eq!(dup_service.status.code(), Some(2));
}

#[test]
fn invalid_service_and_invalid_role_exit_with_code_2() {
    let bad_service = switchboard_cmd()
        .args([
            "fleet-native",
            "window",
            "--config",
            "/tmp/c.json",
            "--service",
            "not-a-service",
            "--json",
        ])
        .output()
        .expect("run bad service");
    assert_eq!(bad_service.status.code(), Some(2));

    let bad_role = switchboard_cmd()
        .args([
            "fleet-native",
            "actions",
            "--pipeline",
            "/tmp/p",
            "--role",
            "nope",
            "--json",
        ])
        .output()
        .expect("run bad role");
    assert_eq!(bad_role.status.code(), Some(2));
}

#[test]
fn malformed_config_json_exits_with_code_1() {
    let dir = temp_dir("malformed");
    let bad_cfg = dir.join("bad.json");
    fs::write(&bad_cfg, "{ not valid json").expect("write bad json");

    let out = switchboard_cmd()
        .args([
            "fleet-native",
            "window",
            "--config",
            bad_cfg.to_str().expect("utf8"),
            "--service",
            "qwen",
            "--json",
        ])
        .output()
        .expect("run malformed config");
    assert_eq!(out.status.code(), Some(1));
    let v: Value = serde_json::from_slice(&out.stdout).expect("parse error json");
    assert_eq!(v["ok"], json!(false));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn actions_missing_pipeline_files_exits_with_code_1() {
    let dir = temp_dir("empty_root");
    let out = switchboard_cmd()
        .args([
            "fleet-native",
            "actions",
            "--pipeline",
            dir.to_str().expect("utf8"),
            "--json",
        ])
        .output()
        .expect("run empty pipeline");
    assert_eq!(out.status.code(), Some(1));
    let v: Value = serde_json::from_slice(&out.stdout).expect("parse error json");
    assert_eq!(v["ok"], json!(false));

    let _ = fs::remove_dir_all(&dir);
}
