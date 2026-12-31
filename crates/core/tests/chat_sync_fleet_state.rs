use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use switchboard_core::frontdoor::sync::{
    encode_thread_jsonl, fleet_chat_path, merge_thread_rows, parse_thread_jsonl, sync_thread_dir,
    validate_handoff_id, FLEET_CHATS_PREFIX,
};
use switchboard_core::frontdoor::thread::ThreadStore;
use switchboard_core::joblog::JobRow;
use switchboard_core::unit::lease::TreeEdit;

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock before epoch")
            .as_nanos();
        let pid = std::process::id();
        let path = std::env::temp_dir().join(format!("switchboard-{label}-{pid}-{nanos}"));
        fs::create_dir_all(&path).expect("create temp dir");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn row_with_id(id: &str, role: &str, text: &str, rating: Option<&str>) -> JobRow {
    JobRow {
        id: Some(id.to_owned()),
        role: Some(role.to_owned()),
        text: Some(text.to_owned()),
        rating: rating.map(str::to_owned),
        handoff_id: Some("handoff-alpha".to_owned()),
        ..JobRow::default()
    }
}

fn row_without_id(role: &str, text: &str) -> JobRow {
    JobRow {
        id: None,
        role: Some(role.to_owned()),
        text: Some(text.to_owned()),
        handoff_id: Some("handoff-alpha".to_owned()),
        ..JobRow::default()
    }
}

#[test]
fn merges_two_machines_without_duplicates_and_preserves_order() {
    let remote = vec![
        row_with_id("t1", "user", "first", None),
        row_without_id("assistant", "ack"),
        row_with_id("t2", "assistant", "second", Some("up")),
    ];
    let local = vec![
        row_with_id("t1", "user", "first", None),
        row_without_id("assistant", "ack"),
        row_without_id("user", "follow-up"),
        row_with_id("t3", "user", "third", None),
    ];

    let merged = merge_thread_rows(&local, &remote);
    assert_eq!(merged.len(), 5);
    assert_eq!(merged[0].id.as_deref(), Some("t1"));
    assert_eq!(merged[1].text.as_deref(), Some("ack"));
    assert_eq!(merged[2].id.as_deref(), Some("t2"));
    assert_eq!(merged[3].text.as_deref(), Some("follow-up"));
    assert_eq!(merged[4].id.as_deref(), Some("t3"));
}

#[test]
fn rating_upsert_replaces_same_id_in_place() {
    let remote = vec![
        row_with_id("t1", "user", "prompt", None),
        row_with_id("t2", "assistant", "answer", Some("up")),
        row_with_id("t3", "user", "next", None),
    ];
    let local = vec![row_with_id("t2", "assistant", "answer", Some("down"))];

    let merged = merge_thread_rows(&local, &remote);
    assert_eq!(merged.len(), 3);
    assert_eq!(merged[1].id.as_deref(), Some("t2"));
    assert_eq!(merged[1].rating.as_deref(), Some("down"));
}

#[test]
fn sync_is_idempotent_when_local_and_remote_match() {
    let dir = TempDir::new("chat-sync-noop");
    let store = ThreadStore::new(dir.path());
    let rows = vec![
        row_with_id("t1", "user", "hello", None),
        row_with_id("t2", "assistant", "world", Some("up")),
    ];
    store
        .append_all("handoff-alpha", &rows)
        .expect("seed local");
    let remote_bytes = encode_thread_jsonl(&rows).expect("encode remote");

    let plan = sync_thread_dir(dir.path(), "handoff-alpha", Some(&remote_bytes)).expect("sync");
    assert_eq!(plan.handoff_id, "handoff-alpha");
    assert_eq!(plan.merged_rows, 2);
    assert!(!plan.local_changed);
    assert!(plan.remote_edit.is_none());
}

#[test]
fn rejects_invalid_handoff_ids() {
    let dir = TempDir::new("chat-sync-invalid");
    for bad in [
        "",
        "../secret",
        "C:bad",
        "a/b",
        "a\\b",
        "bad*id",
        "bad\x07id",
    ] {
        assert!(
            validate_handoff_id(bad).is_err(),
            "expected error for {bad:?}"
        );
        assert!(fleet_chat_path(bad).is_err(), "expected error for {bad:?}");
        assert!(
            sync_thread_dir(dir.path(), bad, None).is_err(),
            "expected sync error for {bad:?}"
        );
    }
}

#[test]
fn round_trips_with_thread_store_and_emits_remote_edit() {
    let dir_a = TempDir::new("chat-sync-a");
    let dir_b = TempDir::new("chat-sync-b");
    let store_a = ThreadStore::new(dir_a.path());
    let store_b = ThreadStore::new(dir_b.path());

    let row1 = row_with_id("t1", "user", "from A", None);
    let row2 = row_with_id("t2", "assistant", "from B", Some("up"));
    store_a.upsert("handoff-alpha", &row1).expect("seed A");
    store_b.upsert("handoff-alpha", &row2).expect("seed B");

    let plan_a = sync_thread_dir(dir_a.path(), "handoff-alpha", None).expect("publish A");
    assert!(!plan_a.local_changed);
    let Some(TreeEdit::Upsert { path, content }) = plan_a.remote_edit else {
        panic!("expected Upsert edit from A");
    };
    assert_eq!(path, format!("{FLEET_CHATS_PREFIX}/handoff-alpha.jsonl"));

    let plan_b = sync_thread_dir(dir_b.path(), "handoff-alpha", Some(&content)).expect("sync B");
    assert!(plan_b.local_changed);
    assert_eq!(plan_b.merged_rows, 2);

    let read_b = store_b.read("handoff-alpha").expect("read B");
    assert_eq!(read_b, vec![row1.clone(), row2.clone()]);

    let Some(TreeEdit::Upsert {
        content: merged_content,
        ..
    }) = plan_b.remote_edit
    else {
        panic!("expected Upsert edit from B");
    };
    let parsed_remote = parse_thread_jsonl("handoff-alpha", &merged_content).expect("parse");
    assert_eq!(parsed_remote, vec![row1, row2]);
}
