use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::json;
use switchboard_core::github::webhooks::{hex_encode, hmac_sha256, WebhookReceiver};
use switchboard_core::github::webhooks_sync::{
    process_and_publish_webhook, validate_delivery_id, VerifiedDeliveryOutcome,
    WebhookDeliveryStore, DEFAULT_MAX_DELIVERY_IDS,
};
use switchboard_core::github::RepoSnapshot;
use switchboard_core::lock::run_tag;
use switchboard_core::unit::lease::{LeaseOutcome, LeaseStore, FLEET_STATE_BRANCH};
use switchboard_core::CoreError;

const SECRET: &[u8] = b"test-webhook-secret-xyz";
const PATH: &str = "/webhook/github";

struct TempDir(PathBuf);

impl TempDir {
    fn new(prefix: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("sb-{prefix}-{}", run_tag()));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        Self(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn sign(body: &[u8]) -> String {
    format!("sha256={}", hex_encode(&hmac_sha256(SECRET, body)))
}

fn base_receiver() -> WebhookReceiver {
    let mut watched = BTreeSet::new();
    watched.insert("org/alpha".to_string());
    WebhookReceiver::new(
        PATH,
        SECRET.to_vec(),
        Some(watched),
        DEFAULT_MAX_DELIVERY_IDS,
    )
}

fn base_snapshot(repo: &str) -> RepoSnapshot {
    RepoSnapshot {
        repo: repo.to_string(),
        read_at: 1_000,
        ..RepoSnapshot::default()
    }
}

fn run_git(cwd: &Path, args: &[&str]) {
    let out = Command::new("git")
        .current_dir(cwd)
        .args(args)
        .output()
        .expect("spawn git");
    assert!(
        out.status.success(),
        "git {:?} failed: {}",
        args,
        String::from_utf8_lossy(&out.stderr)
    );
}

fn init_bare_fleet_state(root: &Path) -> LeaseStore {
    let remote_dir = root.join("remote.git");
    let seed_dir = root.join("seed");
    let scratch_dir = root.join("scratch");
    std::fs::create_dir_all(&remote_dir).unwrap();
    std::fs::create_dir_all(&seed_dir).unwrap();
    std::fs::create_dir_all(&scratch_dir).unwrap();

    run_git(&remote_dir, &["init", "--bare", "--quiet"]);
    run_git(&seed_dir, &["init", "--quiet"]);
    run_git(&seed_dir, &["config", "user.name", "switchboard"]);
    run_git(
        &seed_dir,
        &[
            "config",
            "user.email",
            "switchboard@users.noreply.github.com",
        ],
    );
    std::fs::write(seed_dir.join("README.md"), "seed\n").unwrap();
    run_git(&seed_dir, &["add", "README.md"]);
    run_git(&seed_dir, &["commit", "-m", "seed", "--quiet"]);
    run_git(&seed_dir, &["branch", "-M", FLEET_STATE_BRANCH]);
    run_git(
        &seed_dir,
        &[
            "remote",
            "add",
            "origin",
            remote_dir.to_str().expect("utf8 path"),
        ],
    );
    run_git(
        &seed_dir,
        &["push", "--quiet", "origin", FLEET_STATE_BRANCH],
    );

    LeaseStore::fleet_state(remote_dir.to_str().expect("utf8 path"), scratch_dir)
}

#[test]
fn end_to_end_hmac_verify_apply_and_lease_commit() {
    let temp = TempDir::new("wh-sync-e2e");
    let store = WebhookDeliveryStore::new(temp.path(), 16).expect("store");
    let lease_store = init_bare_fleet_state(temp.path());
    let receiver = base_receiver();
    let mut snapshot = base_snapshot("org/alpha");

    let body = serde_json::to_vec(&json!({
        "action": "opened",
        "repository": { "full_name": "org/alpha" },
        "issue": {
            "number": 42,
            "title": "Fix webhook sync",
            "state": "open",
            "labels": [{ "name": "bug" }],
            "body": "Details"
        }
    }))
    .unwrap();
    let sig = sign(&body);

    let outcome = process_and_publish_webhook(
        &receiver,
        &store,
        &mut snapshot,
        Some(&lease_store),
        "machine-a",
        PATH,
        "issues",
        "deliv-001",
        Some(&sig),
        &body,
        2_000,
    )
    .expect("process webhook");

    match outcome {
        VerifiedDeliveryOutcome::Applied {
            delivery_id,
            outcome,
            lease,
        } => {
            assert_eq!(delivery_id, "deliv-001");
            assert!(outcome.changed);
            assert!(matches!(lease, Some(LeaseOutcome::Committed { .. })));
        }
        other => panic!("unexpected outcome: {other:?}"),
    }

    assert_eq!(snapshot.issues.len(), 1);
    assert_eq!(snapshot.issues[0].number, 42);
    assert_eq!(snapshot.read_at, 2_000);

    let committed = lease_store
        .read_file("snapshots/org/alpha.json")
        .expect("read fleet-state")
        .expect("snapshot blob exists");
    let parsed: RepoSnapshot = serde_json::from_slice(&committed.1).expect("valid snapshot JSON");
    assert_eq!(parsed.issues.len(), 1);
    assert_eq!(parsed.issues[0].title, "Fix webhook sync");
}

#[test]
fn replay_duplicate_rejected_across_store_reload() {
    let temp = TempDir::new("wh-sync-dup");
    let store1 = WebhookDeliveryStore::new(temp.path(), 16).expect("store1");
    let receiver = base_receiver();
    let mut snapshot = base_snapshot("org/alpha");

    let body = serde_json::to_vec(&json!({
        "action": "opened",
        "repository": { "full_name": "org/alpha" },
        "issue": { "number": 7, "title": "First", "state": "open" }
    }))
    .unwrap();
    let sig = sign(&body);

    let first = process_and_publish_webhook(
        &receiver,
        &store1,
        &mut snapshot,
        None,
        "machine-a",
        PATH,
        "issues",
        "deliv-dup-7",
        Some(&sig),
        &body,
        1_100,
    )
    .expect("first delivery");
    assert!(matches!(first, VerifiedDeliveryOutcome::Applied { .. }));

    // Reload a fresh store instance pointing at the same data directory.
    let store2 = WebhookDeliveryStore::new(temp.path(), 16).expect("store2");
    let second = process_and_publish_webhook(
        &receiver,
        &store2,
        &mut snapshot,
        None,
        "machine-a",
        PATH,
        "issues",
        "deliv-dup-7",
        Some(&sig),
        &body,
        1_200,
    )
    .expect("duplicate delivery");
    assert_eq!(
        second,
        VerifiedDeliveryOutcome::DuplicateDelivery {
            delivery_id: "deliv-dup-7".to_string()
        }
    );
}

#[test]
fn unauthenticated_bad_hmac_never_poisons_delivery_ledger() {
    let temp = TempDir::new("wh-sync-poison");
    let store = WebhookDeliveryStore::new(temp.path(), 16).expect("store");
    let receiver = base_receiver();
    let mut snapshot = base_snapshot("org/alpha");

    let body = serde_json::to_vec(&json!({
        "action": "opened",
        "repository": { "full_name": "org/alpha" },
        "issue": { "number": 9, "title": "Real issue", "state": "open" }
    }))
    .unwrap();

    // Missing signature header must fail without recording delivery_id.
    let missing = process_and_publish_webhook(
        &receiver,
        &store,
        &mut snapshot,
        None,
        "machine-a",
        PATH,
        "issues",
        "deliv-poison-9",
        None,
        &body,
        1_500,
    );
    assert!(matches!(missing, Err(CoreError::Refused(_))));

    // Forged signature header must fail without recording delivery_id.
    let bad_sig = format!("sha256={}", "0".repeat(64));
    let forged = process_and_publish_webhook(
        &receiver,
        &store,
        &mut snapshot,
        None,
        "machine-a",
        PATH,
        "issues",
        "deliv-poison-9",
        Some(&bad_sig),
        &body,
        1_500,
    );
    assert!(matches!(forged, Err(CoreError::Refused(_))));
    assert!(store.load().expect("load").seen_order.is_empty());

    // Genuine delivery with the exact same ID must still succeed.
    let good_sig = sign(&body);
    let applied = process_and_publish_webhook(
        &receiver,
        &store,
        &mut snapshot,
        None,
        "machine-a",
        PATH,
        "issues",
        "deliv-poison-9",
        Some(&good_sig),
        &body,
        1_501,
    )
    .expect("real delivery succeeds");
    assert!(matches!(applied, VerifiedDeliveryOutcome::Applied { .. }));
    assert_eq!(snapshot.issues.len(), 1);
}

#[test]
fn fifo_eviction_caps_ledger_at_max_entries() {
    let temp = TempDir::new("wh-sync-fifo");
    let store = WebhookDeliveryStore::new(temp.path(), 2).expect("store");
    let receiver = base_receiver();
    let mut snapshot = base_snapshot("org/alpha");

    for id in ["d1", "d2", "d3"] {
        let body = serde_json::to_vec(&json!({ "zen": "keep it simple" })).unwrap();
        let sig = sign(&body);
        let res = process_and_publish_webhook(
            &receiver,
            &store,
            &mut snapshot,
            None,
            "machine-a",
            PATH,
            "ping",
            id,
            Some(&sig),
            &body,
            1_000,
        )
        .expect("ping ok");
        assert!(matches!(res, VerifiedDeliveryOutcome::PingAck { .. }));
    }

    let ledger = store.load().expect("load ledger");
    assert_eq!(ledger.seen_order, vec!["d2".to_string(), "d3".to_string()]);
}

#[test]
fn failed_cross_repo_apply_does_not_record_delivery_id() {
    let temp = TempDir::new("wh-sync-cross-repo");
    let store = WebhookDeliveryStore::new(temp.path(), 16).expect("store");
    let mut watched = BTreeSet::new();
    watched.insert("org/alpha".to_string());
    watched.insert("org/beta".to_string());
    let receiver = WebhookReceiver::new(PATH, SECRET.to_vec(), Some(watched), 16);
    let mut snapshot = base_snapshot("org/alpha");

    let body = serde_json::to_vec(&json!({
        "action": "opened",
        "repository": { "full_name": "org/beta" },
        "issue": { "number": 5, "title": "Wrong repo", "state": "open" }
    }))
    .unwrap();
    let sig = sign(&body);

    let err = process_and_publish_webhook(
        &receiver,
        &store,
        &mut snapshot,
        None,
        "machine-a",
        PATH,
        "issues",
        "deliv-cross-5",
        Some(&sig),
        &body,
        2_000,
    );
    assert!(matches!(err, Err(CoreError::Refused(_))));
    assert!(store.load().expect("load").seen_order.is_empty());
    assert!(snapshot.issues.is_empty());
}

#[test]
fn ping_ack_and_ignored_path_behavior() {
    let temp = TempDir::new("wh-sync-ping");
    let store = WebhookDeliveryStore::new(temp.path(), 16).expect("store");
    let receiver = base_receiver();
    let mut snapshot = base_snapshot("org/alpha");

    let body = serde_json::to_vec(&json!({ "zen": "responsive" })).unwrap();
    let sig = sign(&body);

    let ignored = process_and_publish_webhook(
        &receiver,
        &store,
        &mut snapshot,
        None,
        "machine-a",
        "/wrong/path",
        "ping",
        "deliv-wrong-path",
        Some(&sig),
        &body,
        1_000,
    )
    .expect("ignored path ok");
    assert_eq!(ignored, VerifiedDeliveryOutcome::IgnoredPath);
    assert!(store.load().expect("load").seen_order.is_empty());

    let ping = process_and_publish_webhook(
        &receiver,
        &store,
        &mut snapshot,
        None,
        "machine-a",
        PATH,
        "ping",
        "deliv-ping-1",
        Some(&sig),
        &body,
        1_001,
    )
    .expect("ping ok");
    assert_eq!(
        ping,
        VerifiedDeliveryOutcome::PingAck {
            delivery_id: "deliv-ping-1".to_string()
        }
    );
}

#[test]
fn rejects_zero_max_entries_and_invalid_delivery_ids() {
    let temp = TempDir::new("wh-sync-invalid");
    assert!(matches!(
        WebhookDeliveryStore::new(temp.path(), 0),
        Err(CoreError::Refused(_))
    ));

    assert!(validate_delivery_id("").is_err());
    assert!(validate_delivery_id(" lead").is_err());
    assert!(validate_delivery_id("trail ").is_err());
    assert!(validate_delivery_id("a/b").is_err());
    assert!(validate_delivery_id("a\\b").is_err());
    assert!(validate_delivery_id("has\nctrl").is_err());
    assert!(validate_delivery_id(&"x".repeat(129)).is_err());
    assert!(validate_delivery_id("abc-123_XYZ").is_ok());
}

#[test]
fn carbon_receiver_in_memory_duplicate_reports_duplicate_delivery() {
    let temp = TempDir::new("wh-sync-inmem-dup");
    let store = WebhookDeliveryStore::new(temp.path(), 16).expect("store");
    let mut rx = base_receiver();
    let mut snap = base_snapshot("org/alpha");
    let body = serde_json::to_vec(&json!({
        "repository": { "full_name": "org/alpha" },
        "action": "opened",
        "issue": { "number": 7, "title": "Dup check", "state": "open" }
    }))
    .unwrap();
    let sig = sign(&body);

    // Pre-populate the receiver's in-memory seen_set with the delivery ID.
    let _ = rx
        .receive(PATH, "issues", "deliv-inmem-1", &sig, &body)
        .unwrap();

    let outcome = process_and_publish_webhook(
        &rx,
        &store,
        &mut snap,
        None,
        "",
        PATH,
        "issues",
        "deliv-inmem-1",
        Some(&sig),
        &body,
        1_200,
    )
    .expect("in-memory duplicate handled");
    assert_eq!(
        outcome,
        VerifiedDeliveryOutcome::DuplicateDelivery {
            delivery_id: "deliv-inmem-1".to_string()
        }
    );
}
