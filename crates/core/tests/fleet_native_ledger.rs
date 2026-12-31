use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::Value;
use switchboard_core::fleet_native::ledger::{
    NativeCheckRecord, NativeDoneCard, NativeLedgerStore,
};
use switchboard_core::fleet_native::pick::NativeFailureClass;
use switchboard_core::reports::from_card;
use switchboard_core::sky::jobs::in_flight;
use switchboard_core::CoreError;

fn temp_state_dir(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock after epoch")
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("switchboard_ledger_test_{tag}_{nanos}"));
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn sample_done_card(id: &str, repo: &str) -> NativeDoneCard {
    NativeDoneCard {
        id: id.to_string(),
        repo: repo.to_string(),
        title: "Wire native ledger".to_string(),
        kind: "star".to_string(),
        lane: "local".to_string(),
        model: "qwen".to_string(),
        outcome: "pass".to_string(),
        failure_mode: None,
        failure_class: NativeFailureClass::CleanPass,
        pr_url: Some("https://github.com/org/alpha/pull/12".to_string()),
        files_changed: Some(2),
        loc_changed: Some(140),
        checks: vec![NativeCheckRecord {
            name: "cargo test".to_string(),
            status: "pass".to_string(),
            note: None,
        }],
        tokens_in: Some(1_000),
        tokens_out: Some(250),
        cost_usd: Some(0.0),
        seconds: Some(42.5),
        attempt: Some(1),
        rounds: Some(1),
        rating: Some("clean".to_string()),
        handoff_id: Some("handoff-1".to_string()),
        escalation_step: Some("step-1".to_string()),
        review_fix_loc: Some(12),
        finished_at: 1_735_600_200,
    }
}

#[test]
fn full_lifecycle_start_in_flight_done_and_report() {
    let dir = temp_state_dir("lifecycle");
    let store = NativeLedgerStore::new(&dir, "Z13").expect("store init");
    assert_eq!(
        store.ledger_path(),
        dir.join("ledger").join("strix-halo.jsonl")
    );
    assert!(store.read_events().expect("empty read").is_empty());

    store
        .record_start(
            "org/alpha#42",
            "org/alpha",
            "star",
            "local",
            "qwen",
            1,
            1_735_600_100,
        )
        .expect("record start");

    let repos = vec!["org/alpha".to_string()];
    let active_events = store.read_events().expect("read after start");
    let active = in_flight(&active_events, &repos);
    assert_eq!(active.len(), 1);

    let card = sample_done_card("org/alpha#42", "org/alpha");
    let row = store.record_done(&card).expect("record done");
    assert_eq!(row.tokens, Some(1_250));

    let after_done_events = store.read_events().expect("read after done");
    assert_eq!(after_done_events.len(), 2);
    assert!(in_flight(&after_done_events, &repos).is_empty());

    let done_path = store
        .done_card_path("org/alpha#42")
        .expect("safe done card path");
    assert_eq!(
        done_path,
        dir.join("jobs").join("done").join("org%2Falpha%2342.json")
    );
    let saved_raw = std::fs::read_to_string(&done_path).expect("read saved done card");
    let saved_json: Value = serde_json::from_str(&saved_raw).expect("valid done card json");
    let report = from_card(&saved_json, &[row]);
    assert_eq!(report.id, "org/alpha#42");
    assert!(
        report.not_checked.is_empty(),
        "normalized pass status should be checked, got {:?}",
        report.not_checked
    );
    assert_eq!(report.cost.tokens, Some(1_250));
    assert_eq!(report.at, Some(1_735_600_200));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn refuses_path_traversal_invalid_repo_and_non_finite_costs() {
    let dir = temp_state_dir("refusals");
    assert!(matches!(
        NativeLedgerStore::new(&dir, "../evil"),
        Err(CoreError::Refused(_))
    ));
    let store = NativeLedgerStore::new(&dir, "mac-mini").expect("store init");
    assert!(matches!(
        store.done_card_path("../escape#1"),
        Err(CoreError::Refused(_))
    ));
    assert!(matches!(
        store.record_start(
            "org/alpha#1",
            "invalid-repo",
            "star",
            "local",
            "qwen",
            1,
            100
        ),
        Err(CoreError::Refused(_))
    ));

    let mut bad_card = sample_done_card("org/alpha#9", "org/alpha");
    bad_card.cost_usd = Some(f64::NAN);
    assert!(matches!(
        store.record_done(&bad_card),
        Err(CoreError::Refused(_))
    ));

    let mut neg_sec = sample_done_card("org/alpha#10", "org/alpha");
    neg_sec.seconds = Some(-1.0);
    assert!(matches!(
        store.record_done(&neg_sec),
        Err(CoreError::Refused(_))
    ));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn carbon_regression_reversible_job_id_encoding_has_zero_collisions() {
    let dir = temp_state_dir("collisions");
    let store = NativeLedgerStore::new(&dir, "mac-mini").expect("store init");
    let p_hash = store.done_card_path("org/alpha#1").expect("hash id");
    let p_under = store.done_card_path("org/alpha__1").expect("underscore id");
    let p_pct = store.done_card_path("org/alpha%231").expect("percent id");
    assert_ne!(p_hash, p_under);
    assert_ne!(p_hash, p_pct);
    assert_ne!(p_under, p_pct);

    assert!(matches!(
        store.done_card_path("org/./1"),
        Err(CoreError::Refused(_))
    ));
    let _ = std::fs::remove_dir_all(&dir);
}
