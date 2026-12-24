//! MCP `waiting`, `sky`, `constellation`, `star` and `errors` with a snapshot file that does not
//! read, and `reports` with a chat thread that does not: the first content item stays what the tool
//! answers without it (for a command, what it prints with `--json`), the warnings come in a second
//! one. And the CLI names what it left out before an error from a file read later, or a refusal.
//! Run against the built binary.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::{json, Value};
use switchboard_core::github::snapshot::SnapshotStore;
use switchboard_core::github::{Issue, RepoSnapshot};

/// An app data folder with one good repo snapshot.
fn data_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("sb-mcpw-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let issue = |number: u64| Issue {
        number,
        title: format!("Issue {number}"),
        state: "open".to_string(),
        labels: vec!["needs-ian".to_string()],
        ..Issue::default()
    };
    let snap = RepoSnapshot {
        repo: "owner/good".to_string(),
        issues: vec![issue(1), issue(2)],
        ..RepoSnapshot::default()
    };
    SnapshotStore::new(&dir).save(&snap).unwrap();
    dir
}

fn command(data: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_switchboard"));
    command.env("SWITCHBOARD_DATA", data);
    command
}

/// The `content` of the MCP `waiting` reply.
fn mcp_waiting(data: &Path, arguments: Value) -> Vec<Value> {
    mcp_content(data, "waiting", arguments)
}

/// The `content` of the MCP reply to `tool`.
fn mcp_content(data: &Path, tool: &str, arguments: Value) -> Vec<Value> {
    content_from(command(data), tool, arguments)
}

/// The `content` of the reply to `tool` from the server `command` starts.
fn content_from(mut command: Command, tool: &str, arguments: Value) -> Vec<Value> {
    let mut server = command
        .arg("mcp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let request = json!({
        "jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": { "name": tool, "arguments": arguments }
    });
    writeln!(server.stdin.take().unwrap(), "{request}").unwrap();
    let output = server.wait_with_output().unwrap();
    let reply: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(reply["result"]["isError"], false, "{reply}");
    reply["result"]["content"].as_array().unwrap().clone()
}

/// What `waiting --json` prints, as a JSON value.
fn cli_waiting(data: &Path) -> Value {
    let output = command(data).args(["waiting", "--json"]).output().unwrap();
    assert!(output.status.success());
    serde_json::from_slice(&output.stdout).unwrap()
}

fn json_of(item: &Value) -> Value {
    assert_eq!(item["type"], "text");
    serde_json::from_str(item["text"].as_str().unwrap()).unwrap()
}

#[test]
fn a_corrupt_snapshot_adds_a_warnings_item_after_the_items_naming_the_file() {
    let data = data_dir("corrupt");
    let bad = SnapshotStore::new(&data).path_for("owner/bad");
    std::fs::write(&bad, "[1, 2").unwrap();

    let content = mcp_waiting(&data, json!({}));

    assert_eq!(content.len(), 3, "{content:?}");
    let items = cli_waiting(&data);
    assert_eq!(items.as_array().unwrap().len(), 2);
    assert_eq!(json_of(&content[0]), items);
    let second = json_of(&content[1]);
    let keys: Vec<&String> = second.as_object().unwrap().keys().collect();
    assert_eq!(keys, vec!["warnings"]);
    let warnings = second["warnings"].as_array().unwrap();
    assert_eq!(warnings.len(), 1);
    assert_eq!(warnings[0]["file"], bad.display().to_string());
    assert!(warnings[0]["reason"]
        .as_str()
        .unwrap()
        .contains(&bad.display().to_string()));

    // `limit` cuts the items, not the warnings.
    let limited = mcp_waiting(&data, json!({ "limit": 1 }));
    assert_eq!(limited.len(), 3);
    assert_eq!(json_of(&limited[0]), json!([items[0]]));
    assert_eq!(json_of(&limited[1]), second);
}

#[test]
fn with_no_corrupt_file_there_is_no_warnings_item() {
    let data = data_dir("clean");
    let content = mcp_waiting(&data, json!({}));
    assert_eq!(content.len(), 2, "{content:?}");
    assert_eq!(json_of(&content[0]), cli_waiting(&data));
    assert!(json_of(&content[1]).get("warnings").is_none());
}

#[test]
fn waiting_names_the_snapshot_file_once_before_a_local_items_error() {
    let data = data_dir("local");
    let bad = SnapshotStore::new(&data).path_for("owner/bad");
    std::fs::write(&bad, "[1, 2").unwrap();
    let local = data.join("waiting").join("local.json");
    std::fs::create_dir_all(local.parent().unwrap()).unwrap();
    std::fs::write(&local, "{ not json").unwrap();

    let output = command(&data).arg("waiting").output().unwrap();

    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8(output.stderr).unwrap();
    let lines: Vec<&str> = stderr.lines().collect();
    assert_eq!(lines.len(), 2, "{stderr}");
    assert!(lines[0].contains(&bad.display().to_string()), "{stderr}");
    assert!(lines[0].ends_with("; skipped, run switchboard refresh"));
    assert!(lines[1].contains(&local.display().to_string()), "{stderr}");
}

#[test]
fn sky_with_a_corrupt_snapshot_keeps_its_rows_and_names_the_file_second() {
    let data = data_dir("sky");
    let bad = SnapshotStore::new(&data).path_for("owner/bad");
    std::fs::write(&bad, "[1, 2").unwrap();

    let content = mcp_content(&data, "sky", json!({}));

    assert_eq!(content.len(), 2, "{content:?}");
    let output = command(&data).args(["sky", "--json"]).output().unwrap();
    assert!(output.status.success());
    let rows: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(rows.as_array().unwrap().len(), 1);
    assert_eq!(json_of(&content[0]), rows);
    let warnings = json_of(&content[1])["warnings"].clone();
    assert_eq!(warnings.as_array().unwrap().len(), 1);
    assert_eq!(warnings[0]["file"], bad.display().to_string());
}

#[test]
fn sky_names_the_snapshot_file_once_before_a_priority_copy_error() {
    let data = data_dir("skyerror");
    let bad = SnapshotStore::new(&data).path_for("owner/bad");
    std::fs::write(&bad, "[1, 2").unwrap();
    std::fs::write(data.join("priority.json"), "{ not json").unwrap();

    let output = command(&data).arg("sky").output().unwrap();

    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8(output.stderr).unwrap();
    let lines: Vec<&str> = stderr.lines().collect();
    assert_eq!(lines.len(), 2, "{stderr}");
    assert!(lines[0].starts_with("switchboard sky: "), "{stderr}");
    assert!(lines[0].contains(&bad.display().to_string()), "{stderr}");
    assert!(lines[0].ends_with("; skipped, run switchboard refresh"));
    assert!(lines[1].starts_with("switchboard sky: parse: "), "{stderr}");
    assert!(lines[1].contains("priority copy"), "{stderr}");
}

#[test]
fn constellation_with_a_corrupt_snapshot_keeps_its_answer_and_names_the_file_second() {
    let data = data_dir("constellation");
    let clean = mcp_content(&data, "constellation", json!({ "repo": "good" }));
    assert_eq!(clean.len(), 1, "{clean:?}");
    let bad = SnapshotStore::new(&data).path_for("owner/bad");
    std::fs::write(&bad, "[1, 2").unwrap();

    let content = mcp_content(&data, "constellation", json!({ "repo": "good" }));

    assert_eq!(content.len(), 2, "{content:?}");
    assert_eq!(json_of(&content[0])["repo"], "owner/good");
    assert_eq!(content[0], clean[0]);
    let second = json_of(&content[1]);
    let keys: Vec<&String> = second.as_object().unwrap().keys().collect();
    assert_eq!(keys, vec!["warnings"]);
    assert_eq!(second["warnings"].as_array().unwrap().len(), 1);
    assert_eq!(second["warnings"][0]["file"], bad.display().to_string());
}

#[test]
fn star_with_a_corrupt_snapshot_keeps_its_facts_and_names_the_file_second() {
    let data = data_dir("star");
    let bad = SnapshotStore::new(&data).path_for("owner/bad");
    std::fs::write(&bad, "[1, 2").unwrap();

    let content = mcp_content(&data, "star", json!({ "repo": "good", "issue": 2 }));

    assert_eq!(content.len(), 2, "{content:?}");
    let output = command(&data)
        .args(["star", "good#2", "--json"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let star: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(star["repo"], "owner/good");
    assert_eq!(json_of(&content[0]), star);
    let second = json_of(&content[1]);
    let keys: Vec<&String> = second.as_object().unwrap().keys().collect();
    assert_eq!(keys, vec!["warnings"]);
    assert_eq!(second["warnings"].as_array().unwrap().len(), 1);
    assert_eq!(second["warnings"][0]["file"], bad.display().to_string());
}

#[test]
fn star_names_the_snapshot_file_once_before_the_two_owners_refusal() {
    let data = data_dir("starowners");
    let other = RepoSnapshot {
        repo: "zed/good".to_string(),
        ..RepoSnapshot::default()
    };
    SnapshotStore::new(&data).save(&other).unwrap();
    let bad = SnapshotStore::new(&data).path_for("owner/bad");
    std::fs::write(&bad, "[1, 2").unwrap();

    let output = command(&data).args(["star", "good#2"]).output().unwrap();

    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8(output.stderr).unwrap();
    let lines: Vec<&str> = stderr.lines().collect();
    assert_eq!(lines.len(), 2, "{stderr}");
    assert!(lines[0].starts_with("switchboard star: "), "{stderr}");
    assert!(lines[0].contains(&bad.display().to_string()), "{stderr}");
    assert!(lines[0].ends_with("; skipped, run switchboard refresh"));
    assert_eq!(
        lines[1],
        "switchboard: good matches owner/good and zed/good; name it as <owner>/good"
    );
}

#[test]
fn reports_with_a_damaged_thread_keeps_its_reports_and_names_the_thread_second() {
    let data = data_dir("reports");
    let done = data.join("fleet-state").join("jobs").join("done");
    std::fs::create_dir_all(&done).unwrap();
    for id in ["job-a", "job-b"] {
        let card = json!({ "id": id, "outcome": "passed" }).to_string();
        std::fs::write(done.join(format!("{id}.json")), card).unwrap();
    }
    std::fs::create_dir_all(data.join("threads")).unwrap();
    std::fs::write(data.join("threads").join("chat-bad.jsonl"), "not a row\n").unwrap();
    let pipeline = Path::new(env!("CARGO_MANIFEST_DIR")).join("../core/tests/fixtures/fleet-stub");
    let reports = || {
        let mut command = command(&data);
        command
            .env("SWITCHBOARD_PIPELINE", &pipeline)
            .env("FLEET_STATE_DIR", data.join("fleet-state"));
        command
    };

    let content = content_from(reports(), "reports", json!({}));

    assert_eq!(content.len(), 2, "{content:?}");
    let output = reports().args(["reports", "--json"]).output().unwrap();
    assert!(output.status.success());
    let listed: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(listed.as_array().unwrap().len(), 2);
    assert_eq!(json_of(&content[0]), listed);
    let second = json_of(&content[1]);
    let keys: Vec<&String> = second.as_object().unwrap().keys().collect();
    assert_eq!(keys, vec!["warnings"]);
    assert_eq!(second["warnings"].as_array().unwrap().len(), 1);
    assert_eq!(second["warnings"][0]["file"], "chat thread chat-bad");

    // `limit` cuts the reports, not the warnings.
    let limited = content_from(reports(), "reports", json!({ "limit": 1 }));
    assert_eq!(limited.len(), 2);
    assert_eq!(json_of(&limited[0]), json!([listed[0]]));
    assert_eq!(json_of(&limited[1]), second);
}

#[test]
fn errors_with_a_corrupt_snapshot_keeps_its_answer_and_names_the_file_second() {
    let data = data_dir("errors");
    let bad = SnapshotStore::new(&data).path_for("owner/bad");
    std::fs::write(&bad, "[1, 2").unwrap();
    let mut server = command(&data);
    server.args(["--role", "satellite"]);

    let content = content_from(server, "errors", json!({}));

    assert_eq!(content.len(), 2, "{content:?}");
    let output = command(&data).args(["errors", "--json"]).output().unwrap();
    assert!(output.status.success());
    let printed: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(json_of(&content[0]), printed);
    let second = json_of(&content[1]);
    let keys: Vec<&String> = second.as_object().unwrap().keys().collect();
    assert_eq!(keys, vec!["warnings"]);
    assert_eq!(second["warnings"].as_array().unwrap().len(), 1);
    assert_eq!(second["warnings"][0]["file"], bad.display().to_string());
}

#[test]
fn errors_names_the_skipped_lines_once_before_a_snapshot_folder_error() {
    let dir = std::env::temp_dir().join(format!("sb-mcpw-errfolder-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("fleet-errors.jsonl"), "{ not a record\n").unwrap();
    std::fs::write(dir.join("snapshot"), "a file where the folder should be").unwrap();

    let output = command(&dir).arg("errors").output().unwrap();

    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8(output.stderr).unwrap();
    let lines: Vec<&str> = stderr.lines().collect();
    assert_eq!(lines.len(), 2, "{stderr}");
    assert_eq!(
        lines[0],
        "switchboard errors: 1 line(s) of fleet-errors.jsonl did not read; skipped"
    );
    assert!(lines[1].starts_with("switchboard errors: "), "{stderr}");
    assert!(lines[1].contains("snapshot"), "{stderr}");
}
