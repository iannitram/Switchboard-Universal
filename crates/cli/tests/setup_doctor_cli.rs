#[path = "../src/setup.rs"]
#[allow(dead_code)]
mod setup;

use std::path::PathBuf;
use std::process::Command;

use serde_json::Value;
use switchboard_core::lock::run_tag;
use switchboard_core::platform::Os;

const BIN: &str = env!("CARGO_BIN_EXE_switchboard");

fn temp_home(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("sb-setup-{label}-{}", run_tag()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn setup_writes_client_configs_preserves_toml_comments_and_rolls_back_byte_identical_on_failure() {
    let home = temp_home("txn");
    let claude_json = home.join(".claude.json");
    let codex_dir = home.join(".codex");
    std::fs::create_dir_all(&codex_dir).unwrap();
    let codex_toml = codex_dir.join("config.toml");

    let original_claude = b"{\n  \"theme\": \"dark\",\n  \"mcpServers\": {\n    \"other\": { \"command\": \"other-mcp\" }\n  }\n}\n";
    let original_codex = b"# top comment\nmodel = \"o3\"\n\n[mcp_servers.switchboard]\ncommand = \"old\"\n\n[other] # trailing comment\nkeep = true\n\n[mcp_servers.switchboard.env]\nFOO = \"bar\"\n";
    std::fs::write(&claude_json, original_claude).unwrap();
    std::fs::write(&codex_toml, original_codex).unwrap();

    // 1. Dry-run touches nothing.
    let dry = Command::new(BIN)
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .args(["setup", "--dry-run", "--exe", BIN, "--json"])
        .output()
        .unwrap();
    assert!(
        dry.status.success(),
        "{}",
        String::from_utf8_lossy(&dry.stderr)
    );
    assert_eq!(std::fs::read(&claude_json).unwrap(), original_claude);
    assert_eq!(std::fs::read(&codex_toml).unwrap(), original_codex);

    // 2. Simulated re-read validation failure rolls back every touched file to byte-identical backup.
    let plans = setup::plan_setup(Os::Linux, &home, None, BIN, None).unwrap();
    let err = setup::apply_plan_with_validator(&plans, BIN, &|path, _| {
        if path.ends_with("config.toml") {
            Err("simulated corrupt re-read".to_string())
        } else {
            Ok(())
        }
    })
    .unwrap_err();
    assert!(err.contains("rolled back"), "{err}");
    assert_eq!(
        std::fs::read(&claude_json).unwrap(),
        original_claude,
        "claude.json must roll back byte-identically when a later client fails"
    );
    assert_eq!(
        std::fs::read(&codex_toml).unwrap(),
        original_codex,
        "config.toml must roll back byte-identically when its re-read fails"
    );

    // 3. Real CLI `switchboard setup` writes, re-reads, validates, and keeps backups.
    let live = Command::new(BIN)
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .args(["setup", "--exe", BIN, "--json"])
        .output()
        .unwrap();
    assert!(
        live.status.success(),
        "{}",
        String::from_utf8_lossy(&live.stderr)
    );

    let parsed_claude: Value =
        serde_json::from_slice(&std::fs::read(&claude_json).unwrap()).unwrap();
    assert_eq!(parsed_claude["theme"], "dark");
    assert_eq!(parsed_claude["mcpServers"]["other"]["command"], "other-mcp");
    assert_eq!(parsed_claude["mcpServers"]["switchboard"]["command"], BIN);
    assert_eq!(
        std::fs::read(home.join(".claude.json.switchboard.bak")).unwrap(),
        original_claude
    );

    let updated_codex = std::fs::read_to_string(&codex_toml).unwrap();
    assert!(updated_codex.contains("keep = true"), "{updated_codex}");
    assert!(
        updated_codex.contains("[mcp_servers.switchboard.env]\nFOO = \"bar\""),
        "{updated_codex}"
    );
    assert!(
        updated_codex.contains("args = [\"mcp\"]"),
        "{updated_codex}"
    );

    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn doctor_succeeds_on_real_server_and_names_failed_step_otherwise() {
    let ok = Command::new(BIN)
        .args(["doctor", "--exe", BIN, "--json"])
        .output()
        .unwrap();
    assert!(
        ok.status.success(),
        "{}",
        String::from_utf8_lossy(&ok.stderr)
    );
    let report: Value = serde_json::from_slice(&ok.stdout).unwrap();
    assert_eq!(report["ok"], true);
    assert!(report["tools"].as_array().unwrap().len() >= 6);

    let home = temp_home("doctor-fail");
    let missing = home.join("no-such-switchboard-bin");
    let bad_spawn = Command::new(BIN)
        .args(["doctor", "--exe", missing.to_str().unwrap(), "--json"])
        .output()
        .unwrap();
    assert_eq!(bad_spawn.status.code(), Some(1));
    let spawn_rep: Value = serde_json::from_slice(&bad_spawn.stdout).unwrap();
    assert_eq!(spawn_rep["ok"], false);
    assert_eq!(spawn_rep["failed_step"], "spawn");

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let bad_init = home.join("bad-init.sh");
        std::fs::write(&bad_init, "#!/bin/sh\necho 'not-json'\n").unwrap();
        std::fs::set_permissions(&bad_init, std::fs::Permissions::from_mode(0o755)).unwrap();
        let out = Command::new(BIN)
            .args(["doctor", "--exe", bad_init.to_str().unwrap(), "--json"])
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(1));
        let rep: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(rep["failed_step"], "initialize");

        let bad_list = home.join("bad-list.sh");
        std::fs::write(
            &bad_list,
            "#!/bin/sh\nread _line\necho '{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{\"protocolVersion\":\"2024-11-05\"}}'\nread _notif\nread _list\necho '{\"jsonrpc\":\"2.0\",\"id\":2,\"result\":{\"tools\":[]}}'\n",
        )
        .unwrap();
        std::fs::set_permissions(&bad_list, std::fs::Permissions::from_mode(0o755)).unwrap();
        let out2 = Command::new(BIN)
            .args(["doctor", "--exe", bad_list.to_str().unwrap(), "--json"])
            .output()
            .unwrap();
        assert_eq!(out2.status.code(), Some(1));
        let rep2: Value = serde_json::from_slice(&out2.stdout).unwrap();
        assert_eq!(rep2["failed_step"], "tools/list");
    }

    let _ = std::fs::remove_dir_all(&home);
}
