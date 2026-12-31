use serde_json::json;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use switchboard_core::fleet_native::ghq::{GhqKind, GhqStore};
use switchboard_core::CoreError;

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn temp_dir(label: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("sb-ghq-{label}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn thirty_queued_creates_are_spaced_monotonically() {
    let dir = temp_dir("thirty");
    let store = GhqStore::new(&dir);
    for i in 0..30 {
        assert!(store
            .enqueue_keyed(
                &format!("i-{i:02}"),
                GhqKind::Issue,
                "org/alpha",
                json!({ "n": i }),
                2,
                1000
            )
            .unwrap());
    }
    let state = store.load().unwrap();
    assert_eq!(state.pending.len(), 30);
    for (idx, item) in state.pending.iter().enumerate() {
        assert_eq!(item.next_attempt_at, 1000 + (idx as i64) * 2);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn duplicate_keys_are_idempotent() {
    let dir = temp_dir("dedup");
    let store = GhqStore::new(&dir);
    assert!(store
        .enqueue_keyed("k1", GhqKind::Comment, "org/alpha", json!({}), 2, 100)
        .unwrap());
    assert!(!store
        .enqueue_keyed("k1", GhqKind::Comment, "org/alpha", json!({}), 2, 100)
        .unwrap());
    assert!(store.mark_completed("k1", 101).unwrap());
    assert!(!store
        .enqueue_keyed("k1", GhqKind::Comment, "org/alpha", json!({}), 2, 200)
        .unwrap());
    let state = store.load().unwrap();
    assert!(state.pending.is_empty());
    assert!(state.completed_keys.contains("k1"));
    assert_eq!(state.last_dispatched_at, Some(101));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn claim_due_respects_order() {
    let dir = temp_dir("claim");
    let store = GhqStore::new(&dir);
    store
        .enqueue_keyed("a", GhqKind::Label, "org/alpha", json!({}), 5, 500)
        .unwrap();
    store
        .enqueue_keyed("b", GhqKind::Milestone, "org/alpha", json!({}), 5, 500)
        .unwrap();
    assert!(store.claim_due(499).unwrap().is_none());
    assert_eq!(store.claim_due(500).unwrap().unwrap().key, "a");
    assert!(store.mark_completed("a", 500).unwrap());
    assert!(store.claim_due(504).unwrap().is_none());
    assert_eq!(store.claim_due(505).unwrap().unwrap().key, "b");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn secondary_rate_limit_requeues_and_bumps_collisions() {
    let dir = temp_dir("rl");
    let store = GhqStore::new(&dir);
    store
        .enqueue_keyed(
            "rl-1",
            GhqKind::PullRequest,
            "org/alpha",
            json!({}),
            2,
            1000,
        )
        .unwrap();
    store
        .enqueue_keyed("rl-2", GhqKind::Issue, "org/alpha", json!({}), 2, 1000)
        .unwrap();
    assert_eq!(
        store.requeue_rate_limited("rl-1", Some(90), 1000).unwrap(),
        1090
    );
    assert_eq!(
        store.requeue_rate_limited("rl-2", Some(5), 1030).unwrap(),
        1091
    );
    let state = store.load().unwrap();
    assert_eq!(state.pending.len(), 2);
    assert!(state.pending[0].next_attempt_at < state.pending[1].next_attempt_at);
    assert_eq!(
        state
            .pending
            .iter()
            .find(|i| i.key == "rl-1")
            .unwrap()
            .attempts,
        1
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn requeue_missing_key_is_refused() {
    let dir = temp_dir("miss");
    let store = GhqStore::new(&dir);
    assert!(matches!(
        store.requeue_rate_limited("nope", None, 1000),
        Err(CoreError::Refused(_))
    ));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn rejects_bad_repos_and_keys() {
    let dir = temp_dir("val");
    let store = GhqStore::new(&dir);
    for r in [
        "",
        "org",
        "org/a/b",
        "../alpha",
        "org/..",
        "./alpha",
        "org/.",
        "org\\alpha",
        "org/alpha\n",
        "-flag/alpha",
        "org/-flag",
        "org/alpha?x=1",
    ] {
        assert!(matches!(
            store.enqueue_keyed("k", GhqKind::Issue, r, json!({}), 2, 100),
            Err(CoreError::Refused(_))
        ));
    }
    for k in ["", " lead", "bad\nkey"] {
        assert!(matches!(
            store.enqueue_keyed(k, GhqKind::Issue, "org/alpha", json!({}), 2, 100),
            Err(CoreError::Refused(_))
        ));
    }
    let _ = std::fs::remove_dir_all(&dir);
}
