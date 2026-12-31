use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use switchboard_core::it::Loadout;
use switchboard_core::loadouts::{
    match_machines_for_needs, LoadoutRegistry, MachineLoadout, PUBLISH_INTERVAL_SECONDS,
    SILENCE_DROP_SECONDS,
};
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

fn loadout_with(read_at: i64, toolchains: &[&str], busy: bool) -> Loadout {
    Loadout {
        read_at,
        clis: vec![("git".to_owned(), true)],
        timed_out: Vec::new(),
        models_loaded: Vec::new(),
        toolchains: toolchains.iter().map(|s| (*s).to_owned()).collect(),
        busy,
        recent_errors: Vec::new(),
    }
}

#[test]
fn publish_due_and_silence_eviction_boundaries() {
    let published_at = 2_000;
    let rec = MachineLoadout::new(
        "node-a",
        published_at,
        loadout_with(published_at, &["rust"], false),
    )
    .expect("valid loadout");

    assert_eq!(PUBLISH_INTERVAL_SECONDS, 60);
    assert_eq!(SILENCE_DROP_SECONDS, 180);
    assert!(!rec.publish_due(published_at + 59));
    assert!(rec.publish_due(published_at + 60));

    assert!(!rec.is_silent(published_at + 180));
    assert!(rec.is_silent(published_at + 181));

    let live = match_machines_for_needs(std::slice::from_ref(&rec), &[], &[], published_at + 180);
    assert_eq!(live.len(), 1);
    let dropped = match_machines_for_needs(&[rec], &[], &[], published_at + 181);
    assert!(dropped.is_empty());
}

#[test]
fn registry_protects_against_out_of_order_stale_snapshots() {
    let dir = TempDir::new("loadouts-registry");
    let registry = LoadoutRegistry::new(dir.path());

    let newer =
        MachineLoadout::new("Z13", 1_100, loadout_with(1_100, &["rust"], false)).expect("newer");
    let stale = MachineLoadout::new("strix-halo", 1_050, loadout_with(1_050, &["rust"], true))
        .expect("stale");
    let equal_ts = MachineLoadout::new("strix-halo", 1_100, loadout_with(1_100, &["rust"], true))
        .expect("equal");

    assert_eq!(newer.machine, "strix-halo");
    registry.upsert(newer).expect("upsert newer");
    registry.upsert(stale).expect("ignore stale");

    let after_stale = registry.load_all().expect("load all");
    assert_eq!(after_stale.len(), 1);
    assert_eq!(after_stale[0].published_at, 1_100);
    assert!(!after_stale[0].loadout.busy);

    registry.upsert(equal_ts).expect("overwrite on equal ts");
    let after_equal = registry.load_all().expect("load all");
    assert!(after_equal[0].loadout.busy);

    assert_eq!(registry.active_at(1_280).expect("active").len(), 1);
    assert!(registry.active_at(1_281).expect("silent").is_empty());
}

#[test]
fn match_machines_filters_needs_exclusions_and_orders_candidates() {
    let now = 5_000;
    let records = vec![
        MachineLoadout::new("node-busy", 4_995, loadout_with(4_995, &["rust"], true))
            .expect("busy"),
        MachineLoadout::new("node-stale", 4_819, loadout_with(4_819, &["rust"], false))
            .expect("stale"),
        MachineLoadout::new(
            "node-excluded",
            4_999,
            loadout_with(4_999, &["rust"], false),
        )
        .expect("excluded"),
        MachineLoadout::new(
            "node-missing",
            4_999,
            loadout_with(4_999, &["python"], false),
        )
        .expect("missing"),
        MachineLoadout::new(
            "node-idle-old",
            4_950,
            loadout_with(4_950, &["rust"], false),
        )
        .expect("idle old"),
        MachineLoadout::new("node-idle-b", 4_990, loadout_with(4_990, &["rust"], false))
            .expect("idle b"),
        MachineLoadout::new("node-idle-a", 4_990, loadout_with(4_990, &["rust"], false))
            .expect("idle a"),
    ];

    let matched = match_machines_for_needs(
        &records,
        &["rust".to_owned()],
        &["node-excluded".to_owned()],
        now,
    );
    let ids: Vec<&str> = matched.iter().map(|m| m.machine.as_str()).collect();
    assert_eq!(
        ids,
        vec!["node-idle-a", "node-idle-b", "node-idle-old", "node-busy"]
    );
}

#[test]
fn tree_edit_round_trip_canonicalizes_machine() {
    let record =
        MachineLoadout::new("Z13", 3_000, loadout_with(3_000, &["rust"], false)).expect("valid");
    let TreeEdit::Upsert { path, content } = record.to_tree_edit().expect("to_tree_edit") else {
        panic!("expected TreeEdit::Upsert");
    };
    assert_eq!(path, "loadouts/strix-halo.json");

    let decoded = MachineLoadout::from_json_bytes(&content).expect("from_json_bytes");
    assert_eq!(decoded, record);
}

#[test]
fn future_skewed_timestamp_is_evicted_from_routing() {
    let now = 10_000;
    let far_future = MachineLoadout::new(
        "node-skewed",
        now + 3_600,
        loadout_with(now, &["rust"], false),
    )
    .expect("valid");
    assert!(far_future.is_silent(now));
    assert!(far_future.publish_due(now));
    assert!(match_machines_for_needs(
        std::slice::from_ref(&far_future),
        &["rust".to_owned()],
        &[],
        now
    )
    .is_empty());
}
