use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use switchboard_core::design_pass::{
    audit_scene_directory, prepare_design_pass_draft, DesignPassDraftInput, PNG_SIGNATURE,
};
use switchboard_core::sky::labels::VIEW_FEATURES;
use switchboard_core::CoreError;

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn temp_dir(prefix: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("{prefix}-{}-{n}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn write_fake_png(path: &Path) {
    let mut bytes = Vec::from(PNG_SIGNATURE);
    bytes.extend_from_slice(&[0x00, 0x00, 0x00, 0x0d, b'I', b'H', b'D', b'R']);
    fs::write(path, bytes).expect("write png");
}

#[test]
fn audit_scene_directory_verifies_all_seven_views_and_detects_corrupt_pngs() {
    let dir = temp_dir("sw-design-scenes");
    for &(view, _) in VIEW_FEATURES {
        write_fake_png(&dir.join(format!("{view}-desktop.png")));
    }

    let full = audit_scene_directory(&dir).expect("audit full");
    assert!(full.all_views_covered);
    assert!(full.ready_for_owner_review);
    assert!(full.missing_views.is_empty());
    assert!(full.invalid_png_files.is_empty());
    assert_eq!(full.views.len(), 7);

    fs::write(dir.join("budget-mobile.png"), b"not-a-real-png").unwrap();
    let broken = audit_scene_directory(&dir).expect("audit broken");
    assert!(!broken.ready_for_owner_review);
    assert_eq!(broken.invalid_png_files, vec!["budget-mobile.png"]);
    assert_eq!(broken.missing_views, vec!["budget"]);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn prepare_design_pass_draft_assigns_sky10_labels_and_enforces_owner_approval_gate() {
    let dir = temp_dir("sw-design-draft");
    write_fake_png(&dir.join("chat-populated.png"));
    write_fake_png(&dir.join("sky-populated.png"));

    let single_view = prepare_design_pass_draft(
        &DesignPassDraftInput {
            title: "Tighten Chat composer spacing".to_string(),
            summary: "Align prompt composer padding with the Astrolabe rail.".to_string(),
            views: vec!["chat".to_string()],
            screenshots: vec!["chat-populated.png".to_string()],
            owner_approved: false,
        },
        Some(&dir),
    )
    .expect("single view draft");
    let expected_fd = vec!["design-pass".to_string(), "feature:frontdoor".to_string()];
    assert_eq!(single_view.labels, expected_fd);
    assert!(!single_view.ready_to_file);

    let cross_view = prepare_design_pass_draft(
        &DesignPassDraftInput {
            title: "Unify header typography across Chat and Sky".to_string(),
            summary: "Use shared heading token across both views.".to_string(),
            views: vec!["chat".to_string(), "sky".to_string()],
            screenshots: vec![
                "chat-populated.png".to_string(),
                "sky-populated.png".to_string(),
            ],
            owner_approved: true,
        },
        Some(&dir),
    )
    .expect("cross view draft");
    let expected_shell = vec!["design-pass".to_string(), "feature:shell".to_string()];
    assert_eq!(cross_view.labels, expected_shell);
    assert!(cross_view.ready_to_file);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn carbon_design_pass_rejects_traversal_unknown_views_and_unverified_pngs() {
    let dir = temp_dir("sw-design-carbon");
    write_fake_png(&dir.join("sky.png"));

    let traversal = prepare_design_pass_draft(
        &DesignPassDraftInput {
            title: "Bad path".to_string(),
            summary: "Attempt traversal.".to_string(),
            views: vec!["sky".to_string()],
            screenshots: vec!["../secret.png".to_string()],
            owner_approved: false,
        },
        Some(&dir),
    );
    assert!(matches!(traversal, Err(CoreError::Refused(_))));

    let bad_view = prepare_design_pass_draft(
        &DesignPassDraftInput {
            title: "Unknown view".to_string(),
            summary: "Nonexistent view.".to_string(),
            views: vec!["nonexistent".to_string()],
            screenshots: vec!["sky.png".to_string()],
            owner_approved: false,
        },
        Some(&dir),
    );
    assert!(matches!(bad_view, Err(CoreError::Refused(_))));

    let missing_png = prepare_design_pass_draft(
        &DesignPassDraftInput {
            title: "Missing file".to_string(),
            summary: "Not on disk.".to_string(),
            views: vec!["sky".to_string()],
            screenshots: vec!["absent.png".to_string()],
            owner_approved: false,
        },
        Some(&dir),
    );
    assert!(matches!(missing_png, Err(CoreError::Refused(_))));
    let _ = fs::remove_dir_all(&dir);
}
