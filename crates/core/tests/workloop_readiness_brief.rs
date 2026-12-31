use switchboard_core::workloop::readiness::{
    compile_brief, evaluate_readiness, max_brief_bytes_for_size, propose_ghost_splits,
    ReadinessLevel, EASY_MAX_BRIEF_BYTES, HARD_MAX_BRIEF_BYTES, LOCAL_MAX_FILES_ALLOWED,
    MEDIUM_MAX_BRIEF_BYTES,
};
use switchboard_core::workloop::{LockedCheck, StarSpec};

fn base_star() -> StarSpec {
    StarSpec {
        repo: "org/app".to_string(),
        issue: 42,
        node_id: Some("node-42".to_string()),
        title: "Implement readiness gate".to_string(),
        size: "medium".to_string(),
        brief: "Add readiness evaluation and brief compilation.".to_string(),
        files_allowed: vec![
            "crates/core/src/a.rs".to_string(),
            "crates/core/src/b.rs".to_string(),
        ],
        locked_test_files: vec!["crates/core/tests/a.rs".to_string()],
        code_map_modules: vec!["workloop".to_string()],
        checks: vec![LockedCheck {
            name: "unit".to_string(),
            command: "cargo test -p switchboard-core".to_string(),
            required_for_good: true,
        }],
    }
}

#[test]
fn size_caps_match_documented_tiers() {
    assert_eq!(max_brief_bytes_for_size("easy"), EASY_MAX_BRIEF_BYTES);
    assert_eq!(max_brief_bytes_for_size("S"), EASY_MAX_BRIEF_BYTES);
    assert_eq!(max_brief_bytes_for_size("s"), EASY_MAX_BRIEF_BYTES);
    assert_eq!(max_brief_bytes_for_size("medium"), MEDIUM_MAX_BRIEF_BYTES);
    assert_eq!(max_brief_bytes_for_size("M"), MEDIUM_MAX_BRIEF_BYTES);
    assert_eq!(max_brief_bytes_for_size("hard"), HARD_MAX_BRIEF_BYTES);
    assert_eq!(max_brief_bytes_for_size("L"), HARD_MAX_BRIEF_BYTES);
    assert_eq!(max_brief_bytes_for_size("unknown"), MEDIUM_MAX_BRIEF_BYTES);
}

#[test]
fn ready_local_star_passes_and_compiles() {
    let star = base_star();
    let report = evaluate_readiness(&star, 32_000, 40);
    assert_eq!(report.level, ReadinessLevel::ReadyLocal);
    assert!(report.reasons.is_empty());
    assert!(report.ghost_splits.is_empty());

    let md = compile_brief(&star).expect("brief should compile");
    assert!(md.contains("org/app#42"));
    assert!(md.contains("Implement readiness gate"));
    assert!(md.contains("crates/core/src/a.rs"));
    assert!(md.contains("crates/core/tests/a.rs"));
    assert!(md.contains("cargo test -p switchboard-core"));
}

#[test]
fn missing_spec_reports_all_missing_fields() {
    let mut star = base_star();
    star.brief = "   ".to_string();
    star.checks.clear();
    star.files_allowed.clear();

    let report = evaluate_readiness(&star, 32_000, 40);
    assert_eq!(report.level, ReadinessLevel::MissingSpec);
    assert_eq!(report.reasons.len(), 3);
    assert!(compile_brief(&star).is_err());
}

#[test]
fn needs_cloud_for_hard_size_or_many_files() {
    let mut hard_star = base_star();
    hard_star.size = "hard".to_string();
    let report = evaluate_readiness(&hard_star, 32_000, 40);
    assert_eq!(report.level, ReadinessLevel::NeedsCloud);
    assert!(!report.reasons.is_empty());

    let mut wide_star = base_star();
    wide_star.files_allowed = (0..=LOCAL_MAX_FILES_ALLOWED)
        .map(|i| format!("crates/core/src/f{i}.rs"))
        .collect();
    let wide_report = evaluate_readiness(&wide_star, 32_000, 40);
    assert_eq!(wide_report.level, ReadinessLevel::NeedsCloud);
    assert!(!wide_report.ghost_splits.is_empty());
}

#[test]
fn needs_split_generates_ghost_splits_for_oversized_brief() {
    let mut star = base_star();
    star.size = "easy".to_string();
    let paragraph = "Specify module contract cleanly.\n\n";
    star.brief = paragraph.repeat((EASY_MAX_BRIEF_BYTES / paragraph.len()) + 10);

    let report = evaluate_readiness(&star, 32_000, 40);
    assert_eq!(report.level, ReadinessLevel::NeedsSplit);
    assert_eq!(report.ghost_splits.len(), 2);
    assert_eq!(report.ghost_splits[0].sub_index, 1);
    assert_eq!(report.ghost_splits[1].sub_index, 2);
    assert!(compile_brief(&star).is_err());
}

#[test]
fn needs_split_handles_zero_window_and_file_chunking() {
    let mut star = base_star();
    star.files_allowed = (0..7).map(|i| format!("src/m{i}.rs")).collect();

    let splits = propose_ghost_splits(&star, 3);
    assert_eq!(splits.len(), 3);
    assert_eq!(splits[0].files_allowed.len(), 3);
    assert_eq!(splits[1].files_allowed.len(), 3);
    assert_eq!(splits[2].files_allowed.len(), 1);
    assert!(splits[0].title.ends_with("(part 1/3)"));

    let report = evaluate_readiness(&star, 0, 40);
    assert_eq!(report.level, ReadinessLevel::NeedsSplit);
    assert!(!report.ghost_splits.is_empty());
}

#[test]
fn massive_single_line_brief_splits_into_bounded_chunks() {
    let mut star = base_star();
    star.size = "easy".to_string();
    star.brief = "word ".repeat((EASY_MAX_BRIEF_BYTES * 3) / 5);

    let splits = propose_ghost_splits(&star, 3);
    assert!(splits.len() >= 3);
    for split in &splits {
        assert!(split.brief.len() <= EASY_MAX_BRIEF_BYTES);
    }
}
