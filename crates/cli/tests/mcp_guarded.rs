//! MCP's guarded writes go through `switchboard_core::guarded` with `CoreWrites` as the adapter,
//! so they follow the CLI's rules: only a snapshot that could be the asked repo stops a request,
//! and an unset app data folder answers with the Error code `setting_missing`.

// The binary crate has no library target, so the module is compiled in directly.
#[path = "../src/mcp.rs"]
#[allow(dead_code)]
mod mcp;

use std::path::{Path, PathBuf};

use mcp::{serve_outside_job_worktree as serve, CoreWrites, ReadCore};
use serde_json::{json, Value};
use switchboard_core::clock::FixedClock;
use switchboard_core::github::snapshot::SnapshotStore;
use switchboard_core::github::RepoSnapshot;
use switchboard_core::rules::Role;
use switchboard_core::waiting::LocalItems;

const NOW: i64 = 1_794_146_400;

struct FakeRead;

impl ReadCore for FakeRead {
    fn call(&self, _: &str, _: &Value) -> Result<Value, switchboard_core::error::ErrorBody> {
        Ok(json!([]))
    }
}

/// A fresh app data folder that knows `o/switchboard`, under a plain (not job-worktree) folder.
fn data(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("sb-mcp-guarded-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let snap = RepoSnapshot {
        repo: "o/switchboard".to_string(),
        read_at: 2000,
        ..Default::default()
    };
    SnapshotStore::new(&dir).save(&snap).unwrap();
    dir
}

fn corrupt(data: &Path, repo: &str) {
    std::fs::write(SnapshotStore::new(data).path_for(repo), "not json").unwrap();
}

/// `request_archive` for `switchboard` as the project manager: whether the reply is an error,
/// and its text.
fn request_archive(data: Option<PathBuf>) -> (bool, String) {
    let merge = |_: &str, _: u64| -> Result<(), String> { panic!("no request tool merges") };
    let writes = CoreWrites {
        merge: &merge,
        fleet: None,
        data,
        clock: &FixedClock::at(NOW),
    };
    let line = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": { "name": "request_archive", "arguments": { "repo": "switchboard" } } });
    let mut out: Vec<u8> = Vec::new();
    serve(
        format!("{line}\n").as_bytes(),
        &mut out,
        &FakeRead,
        Some(Role::ProjectManager),
        &writes,
    )
    .expect("serve");
    let reply: Value = serde_json::from_slice(&out).expect("one reply");
    let result = &reply["result"];
    (
        result["isError"].as_bool().unwrap(),
        result["content"][0]["text"].as_str().unwrap().to_string(),
    )
}

#[test]
fn only_a_corrupt_snapshot_of_the_asked_repo_refuses_a_request() {
    let dir = data("other");
    corrupt(&dir, "o/other");
    let (is_error, text) = request_archive(Some(dir.clone()));
    assert!(!is_error, "{text}");
    assert_eq!(LocalItems::new(&dir).load().unwrap().len(), 1);

    let dir = data("asked");
    corrupt(&dir, "o/switchboard");
    let (is_error, text) = request_archive(Some(dir.clone()));
    assert!(is_error, "{text}");
    let body: Value = serde_json::from_str(&text).unwrap();
    assert!(
        body["message"]
            .as_str()
            .unwrap()
            .ends_with("; run switchboard refresh"),
        "{text}"
    );
    assert!(LocalItems::new(&dir).load().unwrap().is_empty());
}

#[test]
fn an_unset_data_folder_is_setting_missing() {
    let (is_error, text) = request_archive(None);
    assert!(is_error, "{text}");
    let body: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(body["code"], "setting_missing");
    assert_eq!(
        body["message"],
        "request_archive: set SWITCHBOARD_DATA to the app data folder"
    );
}
