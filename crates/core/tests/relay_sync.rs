use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use switchboard_core::relay::{WakeInbox, WakePing};
use switchboard_core::relay_outbox::{PendingWake, RelayOutboxState, RelayOutboxStore};
use switchboard_core::relay_sync::{
    consume_machine_wake, fleet_wake_path, plan_outbox_wake_edits, publish_outbox_wakes,
    FLEET_WAKES_PREFIX,
};
use switchboard_core::unit::lease::{LeaseOutcome, LeaseStore, TreeEdit, FLEET_STATE_BRANCH};
use switchboard_core::CoreError;

static SEQ: AtomicU64 = AtomicU64::new(0);

fn temp_dir(label: &str) -> PathBuf {
    let id = SEQ.fetch_add(1, Ordering::Relaxed);
    let dir =
        std::env::temp_dir().join(format!("sb_relay_sync_{}_{label}_{id}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn pending_wake(target: &str, sender: &str, sent_at: i64, nonce: &str) -> PendingWake {
    PendingWake {
        target_machine: target.to_string(),
        ping: WakePing {
            sender: sender.to_string(),
            sent_at,
            nonce: nonce.to_string(),
        },
        coalesced_count: 1,
        first_queued_at: sent_at,
        last_queued_at: sent_at,
    }
}

fn run_git(cwd: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .arg("-C")
        .arg(cwd)
        .args(args)
        .env("GIT_AUTHOR_NAME", "switchboard")
        .env("GIT_AUTHOR_EMAIL", "switchboard@users.noreply.github.com")
        .env("GIT_COMMITTER_NAME", "switchboard")
        .env(
            "GIT_COMMITTER_EMAIL",
            "switchboard@users.noreply.github.com",
        )
        .output()
        .expect("run git");
    assert!(
        out.status.success(),
        "git {:?} failed: {}",
        args,
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn init_fleet_state_remote(root: &Path) -> PathBuf {
    let bare = root.join("remote.git");
    let seed = root.join("seed");
    std::fs::create_dir_all(&bare).unwrap();
    std::fs::create_dir_all(&seed).unwrap();
    run_git(&bare, &["init", "--bare", "--quiet"]);
    run_git(&seed, &["init", "--quiet"]);
    run_git(&seed, &["checkout", "-b", FLEET_STATE_BRANCH]);
    std::fs::write(seed.join("README.md"), "fleet-state seed\n").unwrap();
    run_git(&seed, &["add", "README.md"]);
    run_git(&seed, &["commit", "--quiet", "-m", "seed"]);
    run_git(&seed, &["remote", "add", "origin", bare.to_str().unwrap()]);
    run_git(&seed, &["push", "--quiet", "origin", FLEET_STATE_BRANCH]);
    bare
}

#[test]
fn fleet_wake_path_canonicalizes_and_rejects_unsafe_tokens() {
    assert_eq!(FLEET_WAKES_PREFIX, "wakes");
    assert_eq!(
        fleet_wake_path("machine-a").unwrap(),
        "wakes/machine-a.json"
    );
    assert_eq!(fleet_wake_path("Z13").unwrap(), "wakes/strix-halo.json");
    for bad in [
        "",
        "  ",
        "../escape",
        "a/b",
        "a\\b",
        "bad name",
        "bad\nname",
    ] {
        assert!(
            matches!(fleet_wake_path(bad), Err(CoreError::Refused(_))),
            "expected refusal for {bad:?}"
        );
    }
}

#[test]
fn plan_outbox_wake_edits_emits_upserts_skips_unchanged_and_deletes_stale() {
    let w_a = pending_wake("machine-a", "worker-b", 1_000, "nonce-a");
    let w_b = pending_wake("worker-b", "machine-a", 1_000, "nonce-b");
    let w_a_bytes = serde_json::to_vec_pretty(&w_a).unwrap();
    let w_b_bytes = serde_json::to_vec_pretty(&w_b).unwrap();

    let mut outbox = RelayOutboxState::default();
    outbox.pending.insert("machine-a".to_string(), w_a);
    let w_c = pending_wake("worker-c", "machine-a", 1_010, "nonce-c");
    let w_c_bytes = serde_json::to_vec_pretty(&w_c).unwrap();
    outbox.pending.insert("worker-c".to_string(), w_c);

    let mut remote = BTreeMap::new();
    remote.insert("wakes/machine-a.json".to_string(), w_a_bytes);
    remote.insert("wakes/worker-b.json".to_string(), w_b_bytes.clone());

    let edits = plan_outbox_wake_edits(&outbox, &remote).unwrap();
    assert_eq!(edits.len(), 2);
    assert_eq!(
        edits[0],
        TreeEdit::Upsert {
            path: "wakes/worker-c.json".to_string(),
            content: w_c_bytes,
        }
    );
    assert_eq!(
        edits[1],
        TreeEdit::DeleteIfPresent {
            path: "wakes/worker-b.json".to_string(),
            expected: Some(w_b_bytes),
        }
    );
}

#[test]
fn rejects_command_bearing_remote_wake_per_adr_0001() {
    let bad_payload = serde_json::json!({
        "target_machine": "machine-a",
        "ping": {
            "sender": "worker-b",
            "sent_at": 1_000,
            "nonce": "nonce-1",
            "command": "rm -rf /"
        },
        "coalesced_count": 1,
        "first_queued_at": 1_000,
        "last_queued_at": 1_000
    });
    let mut remote = BTreeMap::new();
    remote.insert(
        "wakes/machine-a.json".to_string(),
        serde_json::to_vec(&bad_payload).unwrap(),
    );

    let outbox = RelayOutboxState::default();
    let err = plan_outbox_wake_edits(&outbox, &remote).expect_err("command field must be rejected");
    assert!(matches!(err, CoreError::Refused(_)));

    let mut inbox = WakeInbox::new(300, 16);
    let err = consume_machine_wake("machine-a", &remote, &mut inbox, 1_000)
        .expect_err("consumer must reject command field");
    assert!(matches!(err, CoreError::Refused(_)));
}

#[test]
fn rejects_mismatched_target_and_duplicate_canonical_keys() {
    let w_a = pending_wake("machine-a", "worker-b", 1_000, "nonce-a");
    let bytes = serde_json::to_vec(&w_a).unwrap();

    let mut mismatched = BTreeMap::new();
    mismatched.insert("wakes/worker-b.json".to_string(), bytes.clone());
    assert!(matches!(
        plan_outbox_wake_edits(&RelayOutboxState::default(), &mismatched),
        Err(CoreError::Refused(_))
    ));

    let w_sh = pending_wake("strix-halo", "worker-b", 1_000, "nonce-sh");
    let sh_bytes = serde_json::to_vec(&w_sh).unwrap();
    let mut dup = BTreeMap::new();
    dup.insert("Z13".to_string(), sh_bytes.clone());
    dup.insert("wakes/strix-halo.json".to_string(), sh_bytes);
    assert!(matches!(
        plan_outbox_wake_edits(&RelayOutboxState::default(), &dup),
        Err(CoreError::Refused(_))
    ));
}

#[test]
fn consume_machine_wake_accepts_fresh_dedups_replay_and_emits_delete() {
    let w = pending_wake("machine-a", "worker-b", 1_000, "nonce-fresh");
    let bytes = serde_json::to_vec_pretty(&w).unwrap();
    let mut remote = BTreeMap::new();
    remote.insert("wakes/machine-a.json".to_string(), bytes.clone());

    let mut inbox = WakeInbox::new(120, 16);
    let first = consume_machine_wake("machine-a", &remote, &mut inbox, 1_010)
        .unwrap()
        .expect("fresh wake accepted");
    assert_eq!(first.0, w);
    assert_eq!(
        first.1,
        TreeEdit::DeleteIfPresent {
            path: "wakes/machine-a.json".to_string(),
            expected: Some(bytes),
        }
    );

    let replay = consume_machine_wake("machine-a", &remote, &mut inbox, 1_015).unwrap();
    assert!(replay.is_none());

    let missing = consume_machine_wake("worker-b", &remote, &mut inbox, 1_015).unwrap();
    assert!(missing.is_none());
}

#[test]
fn publish_outbox_wakes_noop_when_in_sync() {
    let dir = temp_dir("noop");
    let outbox_store = RelayOutboxStore::new(&dir);
    let remote_repo = init_fleet_state_remote(&dir);
    let lease_store = LeaseStore::fleet_state(remote_repo.to_str().unwrap(), dir.join("scratch"));

    let (edits, outcome) = publish_outbox_wakes(
        &outbox_store,
        &lease_store,
        &BTreeMap::new(),
        "holder-a",
        "sync",
    )
    .unwrap();
    assert!(edits.is_empty());
    assert!(outcome.is_none());
}

#[test]
fn publish_outbox_wakes_commits_and_deletes_via_real_lease_store() {
    let dir = temp_dir("lease_roundtrip");
    let outbox_store = RelayOutboxStore::new(&dir);
    let remote_repo = init_fleet_state_remote(&dir);
    let lease_store = LeaseStore::fleet_state(remote_repo.to_str().unwrap(), dir.join("scratch"));

    let wake = pending_wake("machine-a", "worker-b", 2_000, "nonce-rt");
    let mut state = RelayOutboxState::default();
    state.pending.insert("machine-a".to_string(), wake.clone());
    std::fs::create_dir_all(outbox_store.path().parent().unwrap()).unwrap();
    std::fs::write(
        outbox_store.path(),
        serde_json::to_vec_pretty(&state).unwrap(),
    )
    .unwrap();

    let (edits, outcome) = publish_outbox_wakes(
        &outbox_store,
        &lease_store,
        &BTreeMap::new(),
        "tx-publish-1",
        "publish wake",
    )
    .unwrap();
    assert_eq!(edits.len(), 1);
    assert!(matches!(outcome, Some(LeaseOutcome::Committed { .. })));

    let (_, remote_bytes) = lease_store
        .read_file("wakes/machine-a.json")
        .unwrap()
        .expect("wake file exists on fleet-state");

    let mut remote_map = BTreeMap::new();
    remote_map.insert("wakes/machine-a.json".to_string(), remote_bytes);
    let mut inbox = WakeInbox::new(120, 16);
    let consumed = consume_machine_wake("machine-a", &remote_map, &mut inbox, 2_005)
        .unwrap()
        .expect("wake consumed");
    assert_eq!(consumed.0, wake);

    // Acknowledge locally and publish deletion back to fleet-state.
    assert!(outbox_store.acknowledge("machine-a", "nonce-rt").unwrap());
    let (del_edits, del_outcome) = publish_outbox_wakes(
        &outbox_store,
        &lease_store,
        &remote_map,
        "tx-clear-1",
        "clear acked wake",
    )
    .unwrap();
    assert_eq!(del_edits.len(), 1);
    assert!(matches!(del_outcome, Some(LeaseOutcome::Committed { .. })));
    assert!(lease_store
        .read_file("wakes/machine-a.json")
        .unwrap()
        .is_none());
}

#[test]
fn carbon_rejects_unknown_outer_fields_on_pending_wake() {
    let smuggled = serde_json::json!({
        "target_machine": "machine-a",
        "ping": {
            "sender": "worker-b",
            "sent_at": 1_000,
            "nonce": "nonce-smuggle"
        },
        "coalesced_count": 1,
        "first_queued_at": 1_000,
        "last_queued_at": 1_000,
        "command": "rm -rf /"
    });
    let mut remote = BTreeMap::new();
    remote.insert(
        "wakes/machine-a.json".to_string(),
        serde_json::to_vec(&smuggled).unwrap(),
    );

    let err = plan_outbox_wake_edits(&RelayOutboxState::default(), &remote)
        .expect_err("outer command field must be rejected");
    assert!(matches!(err, CoreError::Refused(_)));

    let mut inbox = WakeInbox::new(300, 16);
    let err = consume_machine_wake("machine-a", &remote, &mut inbox, 1_000)
        .expect_err("consumer must reject outer command field");
    assert!(matches!(err, CoreError::Refused(_)));
}

#[test]
fn carbon_rejects_zero_coalesced_count_and_inverted_timestamps() {
    let mut zero_count = pending_wake("machine-a", "worker-b", 1_000, "nonce-z");
    zero_count.coalesced_count = 0;
    let mut remote = BTreeMap::new();
    remote.insert(
        "wakes/machine-a.json".to_string(),
        serde_json::to_vec(&zero_count).unwrap(),
    );
    assert!(matches!(
        plan_outbox_wake_edits(&RelayOutboxState::default(), &remote),
        Err(CoreError::Refused(_))
    ));

    let mut inverted = pending_wake("machine-a", "worker-b", 1_000, "nonce-inv");
    inverted.first_queued_at = 2_000;
    inverted.last_queued_at = 1_000;
    let mut outbox = RelayOutboxState::default();
    outbox.pending.insert("machine-a".to_string(), inverted);
    assert!(matches!(
        plan_outbox_wake_edits(&outbox, &BTreeMap::new()),
        Err(CoreError::Refused(_))
    ));
}
