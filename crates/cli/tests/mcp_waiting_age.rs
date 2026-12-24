//! MCP `waiting` sends the age of the oldest stored snapshot as its last content block,
//! `{"ageMinutes": n}`; with no snapshot there is no such block, and the other read tools have
//! none. The helpers are those of `mcp_warnings.rs`. Run against the built binary.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::{json, Value};
use switchboard_core::github::snapshot::SnapshotStore;
use switchboard_core::github::{Issue, RepoSnapshot};
use switchboard_core::waiting::{Item, LocalItems, Source};

/// An app data folder with one good repo snapshot.
fn data_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("sb-mcpa-{tag}-{}", std::process::id()));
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

fn json_of(item: &Value) -> Value {
    assert_eq!(item["type"], "text");
    serde_json::from_str(item["text"].as_str().unwrap()).unwrap()
}

/// Asserts `block` is `{"ageMinutes": <whole number>}` and nothing else.
fn assert_age(block: &Value) {
    let note = json_of(block);
    let keys: Vec<&String> = note.as_object().unwrap().keys().collect();
    assert_eq!(keys, vec!["ageMinutes"]);
    assert!(
        note["ageMinutes"].is_u64() || note["ageMinutes"].is_i64(),
        "{note}"
    );
}

#[test]
fn waiting_sends_the_snapshots_age_as_its_last_content_item() {
    let data = data_dir("age");

    let content = content_from(command(&data), "waiting", json!({}));

    assert_eq!(content.len(), 2, "{content:?}");
    assert_eq!(json_of(&content[0]).as_array().unwrap().len(), 2);
    assert_age(&content[1]);
}

#[test]
fn the_age_follows_the_warnings() {
    let data = data_dir("age-warned");
    let bad = SnapshotStore::new(&data).path_for("owner/bad");
    std::fs::write(&bad, "[1, 2").unwrap();

    let content = content_from(command(&data), "waiting", json!({}));

    assert_eq!(content.len(), 3, "{content:?}");
    assert!(json_of(&content[0]).is_array());
    assert!(json_of(&content[1])["warnings"].is_array());
    assert_age(&content[2]);
}

#[test]
fn with_no_snapshot_there_is_no_age() {
    let data = std::env::temp_dir().join(format!("sb-mcpa-local-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    LocalItems::new(&data)
        .add(Item {
            what: "a local step".to_string(),
            why: "it is mine".to_string(),
            source: Source::RunnerStep {
                id: "step-1".to_string(),
            },
            link: "local".to_string(),
            action: "Mark done".to_string(),
            since: 1_800_000_000,
        })
        .unwrap();

    let content = content_from(command(&data), "waiting", json!({}));

    assert_eq!(content.len(), 1, "{content:?}");
    assert_eq!(json_of(&content[0])[0]["what"], "a local step");
}

#[test]
fn the_other_read_tools_send_no_age() {
    let data = data_dir("age-others");
    let pipeline = Path::new(env!("CARGO_MANIFEST_DIR")).join("../core/tests/fixtures/fleet-stub");
    for (tool, arguments) in [
        ("sky", json!({})),
        ("star", json!({ "repo": "good", "issue": 2 })),
        ("constellation", json!({ "repo": "good" })),
        ("reports", json!({})),
        ("budget", json!({})),
        ("errors", json!({})),
    ] {
        let mut server = command(&data);
        server
            .env("SWITCHBOARD_PIPELINE", &pipeline)
            .env("FLEET_STATE_DIR", data.join("fleet-state"));
        if tool == "errors" {
            server.args(["--role", "satellite"]);
        }
        let content = content_from(server, tool, arguments);
        assert_eq!(content.len(), 1, "{tool}: {content:?}");
    }
}
