use std::fs;
use std::path::{Path, PathBuf};

use switchboard_core::roadmap;

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[test]
fn core_lib_has_zero_crate_wide_dead_code_or_unused_variable_suppressions() {
    let lib_rs = fs::read_to_string(repo_root().join("crates/core/src/lib.rs"))
        .expect("read crates/core/src/lib.rs");
    assert!(
        !lib_rs.contains("allow(dead_code") && !lib_rs.contains("allow(unused_variables"),
        "crates/core/src/lib.rs must not suppress dead_code or unused_variables"
    );
}

#[test]
fn roadmap_leaves_only_owner_gated_stage_8_design_pass_in_unspecified() {
    let root = repo_root();
    let roadmap_md = fs::read_to_string(root.join("ROADMAP.md")).expect("read ROADMAP.md");
    let graph = roadmap::graph::parse(&roadmap_md).expect("parse ROADMAP.md");
    let nodes_len = graph.nodes.len();
    assert!(nodes_len >= 199, "expected >= 199 nodes, got {nodes_len}");
    assert_eq!(graph.unspecified.len(), 1);
    assert_eq!(graph.unspecified[0].id, "design-pass");
    assert_eq!(
        graph.unspecified[0].waits_on,
        vec!["shell-scenes".to_string()]
    );

    let lint = roadmap::lint(&root).expect("lint repo roadmap");
    let errs = &lint.errors;
    assert!(errs.is_empty(), "lint errors: {errs:?}");
    let warns = &lint.warnings;
    assert!(warns.is_empty(), "lint warnings: {warns:?}");
}
