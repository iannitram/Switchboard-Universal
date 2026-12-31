use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use switchboard_core::workloop::handoff::{
    build_handoff, DiffStat, HandoffInput, HandoffStore, MAX_MODEL_CLOSING_BYTES,
};
use switchboard_core::workloop::judge::{CheckOutcome, CheckValue, FenceViolation, RoundJudgment};

static COUNTER: AtomicU64 = AtomicU64::new(1);

fn temp_dir(label: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir =
        std::env::temp_dir().join(format!("sb-workloop-ho-{label}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn handoff_assembles_facts_bounds_model_note_and_persists() {
    let dir = temp_dir("persist");
    let store = HandoffStore::new(dir.clone());
    assert!(store.load("org/app#42").unwrap().is_none());

    let judgment = RoundJudgment {
        checks: vec![CheckOutcome {
            name: "unit".to_string(),
            status: CheckValue::NotGood,
            exit_code: 101,
            reason: "assertion failed".to_string(),
            output_tail: "left != right".to_string(),
        }],
        fence_violations: vec![FenceViolation {
            path: "README.md".to_string(),
            reason: "outside files_allowed".to_string(),
        }],
    };
    let long_note = "x".repeat(MAX_MODEL_CLOSING_BYTES + 500);
    let files = vec!["crates/core/src/workloop/mod.rs".to_string()];
    let unknowns = vec!["Verify timeout on slow hardware".to_string()];

    let record = build_handoff(HandoffInput {
        star_id: "org/app#42",
        round: 1,
        lane: "local",
        model: "qwen-coder",
        files_changed: &files,
        diff_stat: DiffStat {
            files_changed: 1,
            insertions: 25,
            deletions: 4,
        },
        judgment: &judgment,
        open_unknowns: &unknowns,
        model_closing_lines: &long_note,
    });

    assert_eq!(record.model_closing_note.len(), MAX_MODEL_CLOSING_BYTES);
    let rendered = record.render();
    assert!(rendered.contains("org/app#42"));
    assert!(rendered.contains("Model-reported closing note (unverified):"));
    assert!(rendered.contains("outside files_allowed"));
    assert!(rendered.contains("Verify timeout on slow hardware"));

    store.save(&record).unwrap();
    let reloaded = HandoffStore::new(dir.clone())
        .load("org/app#42")
        .unwrap()
        .expect("reloaded handoff");
    assert_eq!(reloaded, record);

    let _ = std::fs::remove_dir_all(&dir);
}
