use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use switchboard_core::frontdoor::sync::fleet_chat_path;
use switchboard_core::frontdoor::sync_lease::{
    discover_local_thread_ids, plan_all_threads_sync, publish_threads_with_lease,
};
use switchboard_core::unit::lease::{LeaseStore, FLEET_STATE_BRANCH};
use switchboard_core::CoreError;

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn temp_dir(label: &str) -> PathBuf {
    let id = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("switchboard_chat_sync_{label}_{id}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn run_git(cwd: &Path, args: &[&str]) {
    let out = Command::new("git")
        .args(args)
        .current_dir(cwd)
        .output()
        .expect("run git");
    assert!(
        out.status.success(),
        "git {:?} failed: stdout={} stderr={}",
        args,
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn discovers_local_threads_and_ignores_locks_and_dotfiles() {
    let data_dir = temp_dir("discover");
    let threads = data_dir.join("threads");
    fs::create_dir_all(&threads).unwrap();
    fs::write(threads.join("h-alpha.jsonl"), "{}\n").unwrap();
    fs::write(threads.join("h-beta.jsonl"), "{}\n").unwrap();
    fs::write(threads.join("h-alpha.jsonl.lock"), "pid").unwrap();
    fs::write(threads.join(".hidden.jsonl"), "{}\n").unwrap();
    fs::write(threads.join("README.txt"), "ignore").unwrap();

    let ids = discover_local_thread_ids(&data_dir).expect("discover should succeed");
    assert_eq!(ids, vec!["h-alpha".to_string(), "h-beta".to_string()]);
}

#[test]
fn plan_all_threads_sync_merges_bidirectionally_and_refuses_bad_keys() {
    let data_dir = temp_dir("plan");
    let threads = data_dir.join("threads");
    fs::create_dir_all(&threads).unwrap();

    let local_row = serde_json::to_string(&switchboard_core::joblog::JobRow {
        id: Some("m1".into()),
        role: Some("user".into()),
        text: Some("hello".into()),
        ..Default::default()
    })
    .unwrap();
    fs::write(threads.join("h-local.jsonl"), format!("{local_row}\n")).unwrap();

    let remote_row = serde_json::to_string(&switchboard_core::joblog::JobRow {
        id: Some("m2".into()),
        role: Some("assistant".into()),
        text: Some("world".into()),
        ..Default::default()
    })
    .unwrap();
    let mut remote = BTreeMap::new();
    remote.insert(
        "chats/h-remote.jsonl".to_string(),
        format!("{remote_row}\n").into_bytes(),
    );

    let report = plan_all_threads_sync(&data_dir, &remote).expect("plan should succeed");
    assert_eq!(
        report.synced_threads,
        vec!["h-local".to_string(), "h-remote".to_string()]
    );
    assert_eq!(report.local_updates, 1);
    assert_eq!(report.remote_edits.len(), 1);
    assert!(threads.join("h-remote.jsonl").exists());

    let mut dup = BTreeMap::new();
    dup.insert("h-dup".to_string(), format!("{remote_row}\n").into_bytes());
    dup.insert(
        "chats/h-dup.jsonl".to_string(),
        format!("{remote_row}\n").into_bytes(),
    );
    let err = plan_all_threads_sync(&data_dir, &dup).expect_err("duplicate key must fail");
    assert!(matches!(err, CoreError::Refused(_)));

    let mut bad = BTreeMap::new();
    bad.insert(
        "../secret.jsonl".to_string(),
        format!("{remote_row}\n").into_bytes(),
    );
    let err = plan_all_threads_sync(&data_dir, &bad).expect_err("invalid key must fail");
    assert!(matches!(err, CoreError::Refused(_)));
}

#[test]
fn publish_threads_with_lease_reconciles_against_bare_git_repo() {
    let root = temp_dir("lease_e2e");
    let bare = root.join("remote.git");
    let seed = root.join("seed");
    let data_dir = root.join("data");
    fs::create_dir_all(&bare).unwrap();
    fs::create_dir_all(&seed).unwrap();
    fs::create_dir_all(data_dir.join("threads")).unwrap();

    run_git(&bare, &["init", "--bare", "-b", FLEET_STATE_BRANCH]);
    run_git(&seed, &["init", "-b", FLEET_STATE_BRANCH]);
    run_git(&seed, &["config", "user.name", "Switchboard Test"]);
    run_git(&seed, &["config", "user.email", "test@example.invalid"]);
    fs::write(seed.join("README.md"), "fleet state\n").unwrap();
    run_git(&seed, &["add", "README.md"]);
    run_git(&seed, &["commit", "-m", "init fleet-state"]);
    run_git(&seed, &["remote", "add", "origin", bare.to_str().unwrap()]);
    run_git(&seed, &["push", "-u", "origin", FLEET_STATE_BRANCH]);

    let local_msg = serde_json::to_string(&switchboard_core::joblog::JobRow {
        id: Some("m-10".into()),
        role: Some("user".into()),
        text: Some("sync me".into()),
        ..Default::default()
    })
    .unwrap();
    fs::write(
        data_dir.join("threads").join("h-sync.jsonl"),
        format!("{local_msg}\n"),
    )
    .unwrap();

    let lease = LeaseStore::fleet_state(bare.to_str().unwrap(), root.join("scratch"));
    let (report, outcome) =
        publish_threads_with_lease(&data_dir, &lease, &["h-sync".to_string()], None)
            .expect("publish should succeed");
    assert_eq!(report.synced_threads, vec!["h-sync".to_string()]);
    assert_eq!(report.remote_edits.len(), 1);
    assert!(outcome.is_some());

    let remote_path = fleet_chat_path("h-sync").unwrap();
    let stored = lease
        .read_file(&remote_path)
        .expect("read_file should succeed")
        .expect("thread should exist on fleet-state");
    assert!(String::from_utf8_lossy(&stored.1).contains("sync me"));
}

#[test]
fn carbon_regression_chats_prefix_without_slash_is_not_stripped() {
    let data_dir = temp_dir("prefix_boundary");
    let row = serde_json::to_string(&switchboard_core::joblog::JobRow {
        id: Some("m1".into()),
        role: Some("user".into()),
        text: Some("hi".into()),
        ..Default::default()
    })
    .unwrap();
    let mut remote = BTreeMap::new();
    remote.insert(
        "chats_custom_id".to_string(),
        format!("{row}\n").into_bytes(),
    );
    let report = plan_all_threads_sync(&data_dir, &remote).expect("bare chats_custom_id valid");
    assert_eq!(report.synced_threads, vec!["chats_custom_id".to_string()]);
    assert!(data_dir
        .join("threads")
        .join("chats_custom_id.jsonl")
        .exists());
}
