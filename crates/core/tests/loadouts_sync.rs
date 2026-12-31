use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use switchboard_core::it::Loadout;
use switchboard_core::loadouts::{
    LoadoutRegistry, MachineLoadout, PUBLISH_INTERVAL_SECONDS, SILENCE_DROP_SECONDS,
};
use switchboard_core::loadouts_sync::{hydrate_remote_loadouts, tick_loadout_heartbeat};
use switchboard_core::unit::lease::TreeEdit;
use switchboard_core::CoreError;

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn temp_dir(label: &str) -> PathBuf {
    let id = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("switchboard_loadouts_sync_{label}_{id}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn sample_loadout(read_at: i64) -> Loadout {
    Loadout {
        read_at,
        clis: vec![("git".to_string(), true), ("cargo".to_string(), true)],
        timed_out: Vec::new(),
        models_loaded: vec!["local-7b".to_string()],
        toolchains: vec!["rust-1.95".to_string()],
        busy: false,
        recent_errors: Vec::new(),
    }
}

#[test]
fn publish_cadence_respects_interval_and_force() {
    let reg = LoadoutRegistry::new(&temp_dir("cadence"));
    let empty = BTreeMap::new();

    let d1 = tick_loadout_heartbeat(&reg, "strix-halo", sample_loadout(0), &empty, false, 1_000)
        .expect("initial tick");
    assert!(d1.published);
    assert!(d1.edit.is_some());
    assert_eq!(d1.machine, "strix-halo");
    assert_eq!(d1.active_machines, vec!["strix-halo".to_string()]);
    assert!(d1.evicted_silent.is_empty());

    let d2 = tick_loadout_heartbeat(&reg, "strix-halo", sample_loadout(0), &empty, false, 1_030)
        .expect("mid-interval tick");
    assert!(!d2.published);
    assert!(d2.edit.is_none());

    let d3 = tick_loadout_heartbeat(
        &reg,
        "strix-halo",
        sample_loadout(0),
        &empty,
        false,
        1_000 + PUBLISH_INTERVAL_SECONDS,
    )
    .expect("due tick");
    assert!(d3.published);
    assert!(d3.edit.is_some());

    let d4 = tick_loadout_heartbeat(
        &reg,
        "strix-halo",
        sample_loadout(0),
        &empty,
        true,
        1_000 + PUBLISH_INTERVAL_SECONDS + 10,
    )
    .expect("forced tick");
    assert!(d4.published);
    assert!(d4.edit.is_some());
}

#[test]
fn z13_alias_normalizes_to_strix_halo_and_spoofing_is_refused() {
    let reg = LoadoutRegistry::new(&temp_dir("alias"));
    let empty = BTreeMap::new();

    let decision = tick_loadout_heartbeat(&reg, "Z13", sample_loadout(0), &empty, false, 2_000)
        .expect("Z13 should normalize");
    assert_eq!(decision.machine, "strix-halo");
    assert_eq!(decision.active_machines, vec!["strix-halo".to_string()]);

    let remote_mac = MachineLoadout::new("mac-mini", 2_000, sample_loadout(2_000)).unwrap();
    let TreeEdit::Upsert { content, .. } = remote_mac.to_tree_edit().unwrap() else {
        panic!("expected upsert edit");
    };

    let mut valid_blobs = BTreeMap::new();
    valid_blobs.insert("loadouts/mac-mini.json".to_string(), content.clone());
    assert_eq!(hydrate_remote_loadouts(&reg, &valid_blobs).unwrap(), 1);

    let mut spoof_blobs = BTreeMap::new();
    spoof_blobs.insert("loadouts/desktop-3090ti.json".to_string(), content);
    let err = hydrate_remote_loadouts(&reg, &spoof_blobs).expect_err("spoof must fail");
    assert!(matches!(err, CoreError::Refused(_)));
}

#[test]
fn silence_eviction_partitions_at_180_seconds() {
    let reg = LoadoutRegistry::new(&temp_dir("eviction"));
    let peer = MachineLoadout::new("mac-mini", 1_000, sample_loadout(1_000)).unwrap();
    let TreeEdit::Upsert { path, content } = peer.to_tree_edit().unwrap() else {
        panic!("expected upsert edit");
    };
    let mut blobs = BTreeMap::new();
    blobs.insert(path, content);

    let at_boundary = tick_loadout_heartbeat(
        &reg,
        "strix-halo",
        sample_loadout(0),
        &blobs,
        false,
        1_000 + SILENCE_DROP_SECONDS,
    )
    .expect("boundary tick");
    assert_eq!(
        at_boundary.active_machines,
        vec!["mac-mini".to_string(), "strix-halo".to_string()]
    );
    assert!(at_boundary.evicted_silent.is_empty());

    let after_boundary = tick_loadout_heartbeat(
        &reg,
        "strix-halo",
        sample_loadout(0),
        &BTreeMap::new(),
        false,
        1_000 + SILENCE_DROP_SECONDS + 1,
    )
    .expect("after boundary tick");
    assert_eq!(
        after_boundary.active_machines,
        vec!["strix-halo".to_string()]
    );
    assert_eq!(after_boundary.evicted_silent, vec!["mac-mini".to_string()]);
}

#[test]
fn carbon_regression_duplicate_canonical_keys_and_dot_machine_refused() {
    let reg = LoadoutRegistry::new(&temp_dir("carbon_loadouts"));
    let strix = MachineLoadout::new("strix-halo", 2_000, sample_loadout(2_000)).unwrap();
    let TreeEdit::Upsert { content, .. } = strix.to_tree_edit().unwrap() else {
        panic!("expected upsert");
    };
    let mut dup = BTreeMap::new();
    dup.insert("Z13".to_string(), content.clone());
    dup.insert("loadouts/strix-halo.json".to_string(), content);
    assert!(matches!(
        hydrate_remote_loadouts(&reg, &dup),
        Err(CoreError::Refused(_))
    ));

    let bad_bytes = br#"{"machine":"..","published_at":100,"loadout":{"read_at":100,"clis":[],"models_loaded":[],"toolchains":[],"busy":false,"recent_errors":[]}}"#;
    assert!(matches!(
        MachineLoadout::from_json_bytes(bad_bytes),
        Err(CoreError::Refused(_))
    ));
}
