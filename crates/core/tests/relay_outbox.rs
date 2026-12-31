use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use switchboard_core::it::Loadout;
use switchboard_core::loadouts::MachineLoadout;
use switchboard_core::relay::parse_wake_ping;
use switchboard_core::relay_outbox::{
    plan_wake_for_needs, EnqueueOutcome, RelayOutboxState, RelayOutboxStore,
};
use switchboard_core::CoreError;

static SEQ: AtomicU64 = AtomicU64::new(0);

fn temp_dir(label: &str) -> PathBuf {
    let id = SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "sb_relay_outbox_{}_{label}_{id}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn loadout(machine: &str, published_at: i64, clis: &[&str], busy: bool) -> MachineLoadout {
    MachineLoadout::new(
        machine,
        published_at,
        Loadout {
            read_at: published_at,
            clis: clis.iter().map(|c| ((*c).to_string(), true)).collect(),
            timed_out: Vec::new(),
            models_loaded: Vec::new(),
            toolchains: vec!["rust".to_string()],
            busy,
            recent_errors: Vec::new(),
        },
    )
    .expect("valid machine loadout")
}

#[test]
fn routes_excluding_sender_never_on_and_silent_hosts() {
    let now = 10_000;
    let records = vec![
        loadout("strix-halo", now, &["git"], false),
        loadout("mac-mini", now, &["git"], false),
        loadout("amd-handheld", 10, &["git"], false),
        loadout("desktop-3090ti", now, &["git"], false),
    ];
    let mut state = RelayOutboxState::default();
    let outcome = plan_wake_for_needs(
        &mut state,
        &records,
        "Z13",
        &["git".to_string()],
        &["mac".to_string()],
        60,
        now,
    )
    .expect("plan wake");

    let EnqueueOutcome::Emitted(wake) = outcome else {
        panic!("expected Emitted, got {outcome:?}");
    };
    assert_eq!(wake.target_machine, "desktop-3090ti");
    assert_eq!(wake.ping.sender, "strix-halo");
    assert_eq!(wake.coalesced_count, 1);

    let json_raw = serde_json::to_string(&wake.ping).unwrap();
    assert!(!json_raw.contains("command"));
    assert_eq!(parse_wake_ping(&json_raw).unwrap(), wake.ping);
}

#[test]
fn coalesces_bursts_within_cooldown_and_emits_after_cooldown() {
    let records = vec![loadout("desktop-3090ti", 1_000, &["git"], false)];
    let mut state = RelayOutboxState::default();

    let first = plan_wake_for_needs(&mut state, &records, "Z13", &[], &[], 30, 1_000).unwrap();
    let EnqueueOutcome::Emitted(w1) = first else {
        panic!("expected first wake emitted");
    };

    let second = plan_wake_for_needs(&mut state, &records, "Z13", &[], &[], 30, 1_015).unwrap();
    let EnqueueOutcome::Coalesced(w2) = second else {
        panic!("expected second wake coalesced");
    };
    assert_eq!(w2.ping.nonce, w1.ping.nonce);
    assert_eq!(w2.coalesced_count, 2);
    assert_eq!(w2.first_queued_at, 1_000);
    assert_eq!(w2.last_queued_at, 1_015);

    // At 1_015 + 30 = 1_045, cooldown elapsed -> fresh WakePing emitted.
    let fresh_records = vec![loadout("desktop-3090ti", 1_045, &["git"], false)];
    let third =
        plan_wake_for_needs(&mut state, &fresh_records, "Z13", &[], &[], 30, 1_045).unwrap();
    let EnqueueOutcome::Emitted(w3) = third else {
        panic!("expected fresh wake emitted");
    };
    assert_ne!(w3.ping.nonce, w1.ping.nonce);
    assert_eq!(w3.coalesced_count, 1);
}

#[test]
fn returns_no_eligible_target_when_needs_unmet() {
    let records = vec![loadout("desktop-3090ti", 1_000, &["git"], false)];
    let mut state = RelayOutboxState::default();
    let out = plan_wake_for_needs(
        &mut state,
        &records,
        "Z13",
        &["codex".to_string()],
        &[],
        30,
        1_000,
    )
    .unwrap();
    assert_eq!(out, EnqueueOutcome::NoEligibleTarget);
}

#[test]
fn stale_nonce_ack_does_not_drop_newer_wake() {
    let records = vec![loadout("desktop-3090ti", 1_000, &["git"], false)];
    let mut state = RelayOutboxState::default();
    let EnqueueOutcome::Emitted(w1) =
        plan_wake_for_needs(&mut state, &records, "Z13", &[], &[], 10, 1_000).unwrap()
    else {
        panic!("expected emitted");
    };
    let EnqueueOutcome::Emitted(w2) =
        plan_wake_for_needs(&mut state, &records, "Z13", &[], &[], 10, 1_020).unwrap()
    else {
        panic!("expected second emitted");
    };

    assert!(!state.acknowledge("hyperion", &w1.ping.nonce).unwrap());
    assert!(state.pending.contains_key("desktop-3090ti"));
    assert!(state.acknowledge("hyperion", &w2.ping.nonce).unwrap());
    assert!(state.pending.is_empty());
}

#[test]
fn prunes_expired_entries_and_persists_via_store() {
    let dir = temp_dir("store");
    let store = RelayOutboxStore::new(&dir);
    let records = vec![
        loadout("desktop-3090ti", 1_000, &["git"], false),
        loadout("mac-mini", 1_000, &["git"], false),
    ];

    let out = store
        .enqueue_for_needs(&records, "Z13", &["git".to_string()], &[], 60, 1_000)
        .unwrap();
    assert!(matches!(out, EnqueueOutcome::Emitted(_)));

    let loaded = store.load().unwrap();
    assert_eq!(loaded.pending.len(), 1);

    assert_eq!(store.prune_expired(1_050, 100).unwrap(), 0);
    assert_eq!(store.prune_expired(1_100, 100).unwrap(), 1);
    assert!(store.load().unwrap().pending.is_empty());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn refuses_invalid_sender_backward_skew_and_negative_params() {
    let records = vec![loadout("desktop-3090ti", 1_000, &["git"], false)];
    let mut state = RelayOutboxState::default();

    assert!(matches!(
        plan_wake_for_needs(&mut state, &records, "../bad", &[], &[], 10, 1_000),
        Err(CoreError::Refused(_))
    ));
    assert!(matches!(
        plan_wake_for_needs(&mut state, &records, "Z13", &[], &[], -1, 1_000),
        Err(CoreError::Refused(_))
    ));
    assert!(matches!(
        plan_wake_for_needs(&mut state, &records, "Z13", &[], &[], 10, -5),
        Err(CoreError::Refused(_))
    ));

    let _ = plan_wake_for_needs(&mut state, &records, "Z13", &[], &[], 60, 1_000).unwrap();
    assert!(matches!(
        plan_wake_for_needs(&mut state, &records, "Z13", &[], &[], 60, 990),
        Err(CoreError::Refused(_))
    ));
}

#[test]
fn carbon_refuses_padded_nonce_ack_and_untrusted_target_machine_names() {
    let records = vec![loadout("desktop-3090ti", 1_000, &["git"], false)];
    let mut state = RelayOutboxState::default();
    let EnqueueOutcome::Emitted(w1) =
        plan_wake_for_needs(&mut state, &records, "Z13", &[], &[], 10, 1_000).unwrap()
    else {
        panic!("expected emitted");
    };

    let padded = format!("  {}  ", w1.ping.nonce);
    assert!(matches!(
        state.acknowledge("desktop-3090ti", &padded),
        Err(CoreError::Refused(_))
    ));
    assert!(state.pending.contains_key("desktop-3090ti"));

    let mut tainted = loadout("desktop-3090ti", 1_000, &["git"], false);
    tainted.machine = "bad/machine name".to_string();
    assert!(matches!(
        plan_wake_for_needs(&mut state, &[tainted], "Z13", &[], &[], 10, 1_000),
        Err(CoreError::Refused(_))
    ));
}
