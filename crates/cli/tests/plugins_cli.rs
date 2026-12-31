use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::{json, Value};

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn temp_dir(prefix: &str) -> PathBuf {
    let id = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "switchboard-plugins-cli-{prefix}-{}-{id}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_switchboard"))
}

fn sample_manifest() -> Value {
    json!({
        "id": "quests",
        "version": "0.1.0",
        "title": "Quests",
        "views": [{ "id": "quests-board", "title": "Quests", "entry_html": "views/quests.html" }],
        "commands": [{ "name": "quests-status", "description": "Show status.", "effects": ["read"], "roles": [] }],
        "mcp_tools": [
            {
                "name": "quests_read",
                "description": "Read quests.",
                "effects": ["read"],
                "roles": ["project-manager"],
                "input_schema": { "type": "object" }
            },
            {
                "name": "quests_write",
                "description": "Write quests.",
                "effects": ["write_local"],
                "roles": ["project-manager"],
                "input_schema": { "type": "object" }
            }
        ]
    })
}

#[test]
fn validate_accepts_valid_manifest_json_and_text() {
    let dir = temp_dir("validate-ok");
    let path = dir.join("plugin.json");
    fs::write(&path, serde_json::to_string(&sample_manifest()).unwrap()).unwrap();

    let out = bin()
        .args(["plugins", "validate", path.to_str().unwrap(), "--json"])
        .output()
        .unwrap();
    assert!(out.status.success());
    let parsed: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(parsed["ok"], true);
    assert_eq!(parsed["id"], "quests");

    let out_text = bin()
        .args(["plugins", "validate", "--manifest", path.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(out_text.status.success());
    assert!(String::from_utf8_lossy(&out_text.stdout).contains("plugin quests@0.1.0: ok"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn validate_rejects_core_view_collision_with_exit_1() {
    let dir = temp_dir("validate-collision");
    let path = dir.join("bad.json");
    let mut m = sample_manifest();
    m["views"][0]["id"] = json!("sky");
    fs::write(&path, serde_json::to_string(&m).unwrap()).unwrap();

    let out = bin()
        .args(["plugins", "validate", path.to_str().unwrap(), "--json"])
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
fn list_discovers_plugins_warnings_and_mcp_filters() {
    let dir = temp_dir("list");
    fs::create_dir_all(dir.join("quests")).unwrap();
    fs::write(
        dir.join("quests/plugin.json"),
        serde_json::to_string(&sample_manifest()).unwrap(),
    )
    .unwrap();
    fs::create_dir_all(dir.join("broken")).unwrap();
    fs::write(dir.join("broken/plugin.json"), "{ bad").unwrap();

    let def = bin()
        .args(["plugins", "list", dir.to_str().unwrap(), "--json"])
        .output()
        .unwrap();
    assert!(def.status.success());
    let dj: Value = serde_json::from_slice(&def.stdout).unwrap();
    assert_eq!(dj["plugins"].as_array().unwrap().len(), 1);
    assert!(!dj["warnings"].as_array().unwrap().is_empty());
    assert_eq!(dj["visible_mcp_tools"].as_array().unwrap().len(), 0);

    let pm = bin()
        .args([
            "plugins",
            "list",
            dir.to_str().unwrap(),
            "--role",
            "project-manager",
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(&pm.stdout).unwrap()["visible_mcp_tools"]
            .as_array()
            .unwrap()
            .len(),
        2
    );

    let wt = bin()
        .args([
            "plugins",
            "list",
            dir.to_str().unwrap(),
            "--role",
            "project-manager",
            "--in-worktree",
            "--json",
        ])
        .output()
        .unwrap();
    // Inside a job worktree (MCP-3), write_local is stripped while pure read remains visible.
    assert_eq!(
        serde_json::from_slice::<Value>(&wt.stdout).unwrap()["visible_mcp_tools"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn unknown_flag_missing_subcommand_and_bad_role_exit_2() {
    assert_eq!(
        bin()
            .args(["plugins", "validate", "--bogus"])
            .output()
            .unwrap()
            .status
            .code(),
        Some(2)
    );
    assert_eq!(
        bin()
            .args(["--bogus", "plugins", "list", "."])
            .output()
            .unwrap()
            .status
            .code(),
        Some(2)
    );
    assert_eq!(
        bin().args(["plugins"]).output().unwrap().status.code(),
        Some(2)
    );
    assert_eq!(
        bin()
            .args(["plugins", "list", ".", "--role", "bad", "--json"])
            .output()
            .unwrap()
            .status
            .code(),
        Some(2)
    );
    assert_eq!(
        bin()
            .args(["plugins", "validate", "--manifest="])
            .output()
            .unwrap()
            .status
            .code(),
        Some(2)
    );
}

#[test]
fn list_extra_positional_argument_exits_2() {
    assert_eq!(
        bin()
            .args(["plugins", "list", "one", "two"])
            .output()
            .unwrap()
            .status
            .code(),
        Some(2)
    );
}
