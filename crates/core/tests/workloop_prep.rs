use std::fs;
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::json;
use switchboard_core::workloop::prep::{
    compile_prep_star, compile_prep_star_from_repo_root, PrepNodeInput,
};
use switchboard_core::workloop::ReadinessLevel;
use switchboard_core::CoreError;

static SEQ: AtomicU64 = AtomicU64::new(0);

fn sample_input(size: &str, problem: &str) -> PrepNodeInput {
    PrepNodeInput {
        repo: "org/alpha".to_string(),
        issue: 42,
        title: "Add native prep check compiler".to_string(),
        size: size.to_string(),
        problem: problem.to_string(),
        acceptance: vec!["Compiles node JSON into StarSpec".to_string()],
        context_notes: vec!["Keep files_allowed disjoint from test_files".to_string()],
    }
}

fn sample_node_json(
    id: &str,
    files_allowed: Vec<&str>,
    test_files: Vec<&str>,
    cmd: &str,
) -> String {
    json!({
        "id": id,
        "what": "Prep compiler",
        "expectations": ["Disjoint fences"],
        "files_allowed": files_allowed,
        "test_files": test_files,
        "verify": [{ "name": "unit", "cmd": cmd }],
        "code_map_entries": ["crates/core/src/workloop/prep.rs"]
    })
    .to_string()
}

#[test]
fn compiles_valid_node_into_ready_local_star_spec() {
    let input = sample_input("medium", "Compile prep node specs cleanly.");
    let raw = sample_node_json(
        "workloop-prep",
        vec!["crates/core/src/workloop/prep.rs", "docs/code-map.md"],
        vec!["crates/core/tests/workloop_prep.rs"],
        "cargo test -p switchboard-core --test workloop_prep",
    );

    let out = compile_prep_star(&input, &raw, "workloop-prep").expect("compile");
    assert_eq!(out.spec.star_id(), "org/alpha#42");
    assert_eq!(out.spec.node_id.as_deref(), Some("workloop-prep"));
    assert_eq!(out.spec.checks.len(), 1);
    assert!(out.spec.checks[0].required_for_good);
    assert_eq!(out.readiness.level, ReadinessLevel::ReadyLocal);
    assert!(out
        .compiled_brief
        .as_deref()
        .unwrap()
        .contains("## Locked Checks"));
}

#[test]
fn refuses_overlapping_files_allowed_and_test_files() {
    let input = sample_input("easy", "Overlap test.");
    let raw = sample_node_json(
        "bad-fence",
        vec![
            "crates/core/src/workloop/prep.rs",
            "crates/core/tests/workloop_prep.rs",
        ],
        vec!["crates/core/tests/workloop_prep.rs"],
        "cargo test",
    );
    let err = compile_prep_star(&input, &raw, "bad-fence").expect_err("must refuse overlap");
    assert!(matches!(err, CoreError::Refused(_)));
}

#[test]
fn refuses_path_traversal_in_node_id_and_file_lists() {
    let input = sample_input("easy", "Traversal check.");
    let raw = sample_node_json(
        "../escape",
        vec!["crates/core/src/lib.rs"],
        vec!["crates/core/tests/t.rs"],
        "cargo test",
    );
    assert!(matches!(
        compile_prep_star(&input, &raw, "../escape"),
        Err(CoreError::Refused(_))
    ));

    let bad_path = sample_node_json(
        "clean-id",
        vec!["crates/../secret.rs"],
        vec!["crates/core/tests/t.rs"],
        "cargo test",
    );
    assert!(matches!(
        compile_prep_star(&input, &bad_path, "clean-id"),
        Err(CoreError::Refused(_))
    ));
}

#[test]
fn refuses_multiline_or_control_char_verify_commands() {
    let input = sample_input("easy", "Command newline injection.");
    let raw = sample_node_json(
        "cmd-inject",
        vec!["crates/core/src/lib.rs"],
        vec!["crates/core/tests/t.rs"],
        "cargo test\nrm -rf /",
    );
    assert!(matches!(
        compile_prep_star(&input, &raw, "cmd-inject"),
        Err(CoreError::Refused(_))
    ));
}

#[test]
fn refuses_mismatched_node_id() {
    let input = sample_input("easy", "Mismatch.");
    let raw = sample_node_json(
        "node-a",
        vec!["crates/core/src/lib.rs"],
        vec!["crates/core/tests/t.rs"],
        "cargo test",
    );
    assert!(matches!(
        compile_prep_star(&input, &raw, "node-b"),
        Err(CoreError::Refused(_))
    ));
}

#[test]
fn flags_oversized_brief_for_split_in_readiness_report() {
    let huge_problem = "x".repeat(8_000);
    let input = sample_input("easy", &huge_problem);
    let raw = sample_node_json(
        "huge-easy",
        vec!["crates/core/src/lib.rs"],
        vec!["crates/core/tests/t.rs"],
        "cargo test",
    );
    let out = compile_prep_star(&input, &raw, "huge-easy").expect("compile");
    assert_eq!(out.readiness.level, ReadinessLevel::NeedsSplit);
    assert!(out.compiled_brief.is_none());
}

#[test]
fn loads_and_compiles_from_repo_root_and_blocks_traversal() {
    let id = SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("sb-prep-root-{}-{id}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("roadmap/nodes")).expect("mkdir");
    let raw = sample_node_json(
        "sample-node",
        vec!["crates/core/src/lib.rs"],
        vec!["crates/core/tests/t.rs"],
        "cargo test",
    );
    fs::write(dir.join("roadmap/nodes/sample-node.json"), raw).expect("write");

    let input = sample_input("medium", "From disk.");
    let compiled =
        compile_prep_star_from_repo_root(&dir, &input, "sample-node").expect("from root");
    assert_eq!(compiled.spec.node_id.as_deref(), Some("sample-node"));

    assert!(matches!(
        compile_prep_star_from_repo_root(&dir, &input, "../sample-node"),
        Err(CoreError::Refused(_))
    ));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn carbon_refuses_missing_codemap_entries_test_overlap_and_nul_bytes() {
    let mut bad_problem = sample_input("easy", "has\0nul");
    let raw = sample_node_json(
        "clean-node",
        vec!["crates/core/src/workloop/prep.rs"],
        vec!["crates/core/tests/workloop_prep.rs"],
        "cargo test",
    );
    assert!(matches!(
        compile_prep_star(&bad_problem, &raw, "clean-node"),
        Err(CoreError::Refused(_))
    ));

    bad_problem.problem = "Valid problem".to_string();
    let missing_cm = json!({
        "id": "no-cm",
        "files_allowed": ["crates/core/src/workloop/prep.rs"],
        "test_files": ["crates/core/tests/workloop_prep.rs"],
        "verify": [{ "name": "unit", "cmd": "cargo test" }],
        "code_map_entries": []
    })
    .to_string();
    assert!(matches!(
        compile_prep_star(&bad_problem, &missing_cm, "no-cm"),
        Err(CoreError::Refused(_))
    ));

    let cm_overlaps_test = json!({
        "id": "overlap-cm",
        "files_allowed": ["crates/core/src/workloop/prep.rs"],
        "test_files": ["crates/core/tests/workloop_prep.rs"],
        "verify": [{ "name": "unit", "cmd": "cargo test" }],
        "code_map_entries": ["crates/core/tests/workloop_prep.rs"]
    })
    .to_string();
    assert!(matches!(
        compile_prep_star(&bad_problem, &cm_overlaps_test, "overlap-cm"),
        Err(CoreError::Refused(_))
    ));
}
