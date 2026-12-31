use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use switchboard_core::fleet_native::ledger::{
    NativeCheckRecord, NativeDoneCard, NativeLedgerStore,
};
use switchboard_core::fleet_native::pick::NativeFailureClass;
use switchboard_core::fleet_native::status::{
    inspect_fleet_status, ActiveJobHealth, DEFAULT_STALE_RUN_SECS,
};
use switchboard_core::it::Loadout;
use switchboard_core::loadouts::MachineLoadout;
use switchboard_core::CoreError;

static SEQ: AtomicU64 = AtomicU64::new(0);

fn temp_state_dir(label: &str) -> PathBuf {
    let id = SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "sb_fleet_status_{}_{label}_{id}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp state dir");
    dir
}

fn sample_done_card(id: &str, repo: &str, outcome: &str, finished_at: i64) -> NativeDoneCard {
    NativeDoneCard {
        id: id.to_string(),
        repo: repo.to_string(),
        title: "Sample job".to_string(),
        kind: "star".to_string(),
        lane: "local".to_string(),
        model: "qwen".to_string(),
        outcome: outcome.to_string(),
        failure_mode: None,
        failure_class: if outcome == "pass" {
            NativeFailureClass::CleanPass
        } else {
            NativeFailureClass::CodingFailure
        },
        pr_url: None,
        files_changed: Some(1),
        loc_changed: Some(20),
        checks: vec![NativeCheckRecord {
            name: "test".to_string(),
            status: "pass".to_string(),
            note: None,
        }],
        tokens_in: Some(100),
        tokens_out: Some(50),
        cost_usd: Some(0.0),
        seconds: Some(12.0),
        attempt: Some(1),
        rounds: Some(1),
        rating: None,
        handoff_id: None,
        escalation_step: None,
        review_fix_loc: None,
        finished_at,
    }
}

fn sample_loadout(machine: &str, published_at: i64) -> MachineLoadout {
    MachineLoadout::new(
        machine,
        published_at,
        Loadout {
            read_at: published_at,
            clis: vec![("git".to_string(), true)],
            timed_out: Vec::new(),
            models_loaded: Vec::new(),
            toolchains: vec!["rust".to_string()],
            busy: true,
            recent_errors: Vec::new(),
        },
    )
    .expect("valid loadout")
}

#[test]
fn empty_or_missing_ledger_dir_returns_empty_status() {
    let dir = temp_state_dir("empty");
    let status = inspect_fleet_status(&dir, None, 10_000, DEFAULT_STALE_RUN_SECS)
        .expect("missing ledger dir succeeds");
    assert!(status.scanned_machines.is_empty());
    assert!(status.active_jobs.is_empty());
    assert_eq!(status.stale_count, 0);
    assert_eq!(status.completed_count, 0);
    assert_eq!(status.failed_done_count, 0);
}

#[test]
fn start_and_end_pairing_closes_job_and_counts_outcomes() {
    let dir = temp_state_dir("pair");
    let store = NativeLedgerStore::new(&dir, "machine-a").expect("store init");
    store
        .record_start(
            "org/alpha#1",
            "org/alpha",
            "star",
            "local",
            "qwen",
            1,
            1_000,
        )
        .unwrap();
    store
        .record_start(
            "org/alpha#2",
            "org/alpha",
            "star",
            "local",
            "qwen",
            1,
            1_050,
        )
        .unwrap();
    store
        .record_done(&sample_done_card("org/alpha#1", "org/alpha", "pass", 1_100))
        .unwrap();
    store
        .record_done(&sample_done_card("org/alpha#2", "org/alpha", "fail", 1_200))
        .unwrap();

    let status = inspect_fleet_status(&dir, None, 1_300, DEFAULT_STALE_RUN_SECS).unwrap();
    assert_eq!(status.scanned_machines, vec!["machine-a".to_string()]);
    assert!(status.active_jobs.is_empty());
    assert_eq!(status.stale_count, 0);
    assert_eq!(status.completed_count, 2);
    assert_eq!(status.failed_done_count, 1);
}

#[test]
fn reopened_retry_attempt_after_earlier_end_is_reported_active() {
    let dir = temp_state_dir("retry");
    let store = NativeLedgerStore::new(&dir, "worker-b").expect("store init");
    store
        .record_start(
            "org/alpha#7",
            "org/alpha",
            "star",
            "local",
            "qwen",
            1,
            1_000,
        )
        .unwrap();
    store
        .record_done(&sample_done_card("org/alpha#7", "org/alpha", "fail", 1_200))
        .unwrap();
    store
        .record_start(
            "org/alpha#7",
            "org/alpha",
            "star",
            "local",
            "qwen",
            2,
            1_500,
        )
        .unwrap();

    let status = inspect_fleet_status(&dir, None, 1_600, DEFAULT_STALE_RUN_SECS).unwrap();
    assert_eq!(status.active_jobs.len(), 1);
    let job = &status.active_jobs[0];
    assert_eq!(job.id, "org/alpha#7");
    assert_eq!(job.machine, "worker-b");
    assert_eq!(job.started_at, 1_500);
    assert_eq!(job.elapsed_secs, 100);
    assert_eq!(job.health, ActiveJobHealth::Healthy);
    assert_eq!(status.stale_count, 0);
    assert_eq!(status.completed_count, 1);
    assert_eq!(status.failed_done_count, 1);
}

#[test]
fn done_card_fallback_closes_start_without_end_event() {
    let dir = temp_state_dir("done_fallback");
    let store = NativeLedgerStore::new(&dir, "machine-a").expect("store init");
    store
        .record_start(
            "org/alpha#9",
            "org/alpha",
            "star",
            "local",
            "qwen",
            1,
            2_000,
        )
        .unwrap();

    let done_path = store.done_card_path("org/alpha#9").unwrap();
    std::fs::create_dir_all(done_path.parent().unwrap()).unwrap();
    let card = sample_done_card("org/alpha#9", "org/alpha", "pass", 2_100);
    std::fs::write(&done_path, serde_json::to_string(&card).unwrap()).unwrap();

    let status = inspect_fleet_status(&dir, None, 2_500, DEFAULT_STALE_RUN_SECS).unwrap();
    assert!(status.active_jobs.is_empty());
    assert_eq!(status.completed_count, 1);
    assert_eq!(status.failed_done_count, 0);
}

#[test]
fn detects_stale_timeout_and_sorts_deterministically() {
    let dir = temp_state_dir("stale");
    let store_b = NativeLedgerStore::new(&dir, "worker-b").expect("store b");
    let store_a = NativeLedgerStore::new(&dir, "machine-a").expect("store a");
    store_b
        .record_start(
            "org/alpha#2",
            "org/alpha",
            "star",
            "local",
            "qwen",
            1,
            1_000,
        )
        .unwrap();
    store_a
        .record_start(
            "org/alpha#1",
            "org/alpha",
            "star",
            "local",
            "qwen",
            1,
            1_000,
        )
        .unwrap();
    store_a
        .record_start(
            "org/alpha#3",
            "org/alpha",
            "star",
            "local",
            "qwen",
            1,
            4_500,
        )
        .unwrap();

    let status = inspect_fleet_status(&dir, None, 4_600, DEFAULT_STALE_RUN_SECS).unwrap();
    assert_eq!(
        status.scanned_machines,
        vec!["machine-a".to_string(), "worker-b".to_string()]
    );
    assert_eq!(status.active_jobs.len(), 3);
    assert_eq!(status.active_jobs[0].id, "org/alpha#1");
    assert_eq!(status.active_jobs[0].machine, "machine-a");
    assert_eq!(status.active_jobs[0].health, ActiveJobHealth::StaleTimeout);
    assert_eq!(status.active_jobs[1].id, "org/alpha#2");
    assert_eq!(status.active_jobs[1].machine, "worker-b");
    assert_eq!(status.active_jobs[1].health, ActiveJobHealth::StaleTimeout);
    assert_eq!(status.active_jobs[2].id, "org/alpha#3");
    assert_eq!(status.active_jobs[2].health, ActiveJobHealth::Healthy);
    assert_eq!(status.stale_count, 2);
}

#[test]
fn detects_silent_machine_via_active_loadouts() {
    let dir = temp_state_dir("silent");
    let store_a = NativeLedgerStore::new(&dir, "machine-a").unwrap();
    let store_b = NativeLedgerStore::new(&dir, "worker-b").unwrap();
    store_a
        .record_start(
            "org/alpha#1",
            "org/alpha",
            "star",
            "local",
            "qwen",
            1,
            10_000,
        )
        .unwrap();
    store_b
        .record_start(
            "org/alpha#2",
            "org/alpha",
            "star",
            "local",
            "qwen",
            1,
            10_000,
        )
        .unwrap();

    let loadouts = vec![
        sample_loadout("machine-a", 10_050),
        sample_loadout("worker-b", 9_000),
    ];
    let status =
        inspect_fleet_status(&dir, Some(&loadouts), 10_100, DEFAULT_STALE_RUN_SECS).unwrap();
    assert_eq!(status.active_jobs.len(), 2);
    assert_eq!(status.active_jobs[0].health, ActiveJobHealth::Healthy);
    assert_eq!(status.active_jobs[1].health, ActiveJobHealth::SilentMachine);
    assert_eq!(status.stale_count, 1);
}

#[test]
fn detects_clock_skew_when_started_in_future() {
    let dir = temp_state_dir("skew");
    let store = NativeLedgerStore::new(&dir, "machine-a").unwrap();
    store
        .record_start(
            "org/alpha#5",
            "org/alpha",
            "star",
            "local",
            "qwen",
            1,
            20_000,
        )
        .unwrap();

    let status = inspect_fleet_status(&dir, None, 19_000, DEFAULT_STALE_RUN_SECS).unwrap();
    assert_eq!(status.active_jobs.len(), 1);
    assert_eq!(status.active_jobs[0].health, ActiveJobHealth::ClockSkew);
    assert_eq!(status.active_jobs[0].elapsed_secs, 0);
    assert_eq!(status.stale_count, 1);
}

#[test]
fn refuses_non_positive_stale_threshold_and_malformed_jsonl() {
    let dir = temp_state_dir("errors");
    let err = inspect_fleet_status(&dir, None, 1_000, 0).expect_err("0 must fail");
    assert!(matches!(err, CoreError::Refused(_)));
    let err = inspect_fleet_status(&dir, None, 1_000, -10).expect_err("negative must fail");
    assert!(matches!(err, CoreError::Refused(_)));

    let ledger_dir = dir.join("ledger");
    std::fs::create_dir_all(&ledger_dir).unwrap();
    std::fs::write(ledger_dir.join("machine-a.jsonl"), "{not valid json\n").unwrap();
    let err = inspect_fleet_status(&dir, None, 1_000, DEFAULT_STALE_RUN_SECS)
        .expect_err("malformed jsonl must fail");
    assert!(matches!(err, CoreError::Parse(_)));
}

#[test]
fn carbon_refuses_duplicate_canonical_ledger_stems() {
    let dir = temp_state_dir("dup_alias");
    let ledger_dir = dir.join("ledger");
    std::fs::create_dir_all(&ledger_dir).unwrap();
    let ev = r#"{"event":"start","id":"org/alpha#1","at":1000}"#;
    std::fs::write(ledger_dir.join("Z13.jsonl"), format!("{ev}\n")).unwrap();
    std::fs::write(ledger_dir.join("strix-halo.jsonl"), format!("{ev}\n")).unwrap();

    let err = inspect_fleet_status(&dir, None, 1_100, DEFAULT_STALE_RUN_SECS)
        .expect_err("duplicate canonical machine ledger files must be refused");
    assert!(matches!(err, CoreError::Refused(_)));
    let _ = std::fs::remove_dir_all(&dir);
}
