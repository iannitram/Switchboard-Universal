use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::{json, Value};
use switchboard_core::design_pass::PNG_SIGNATURE;
use switchboard_core::sky::labels::VIEW_FEATURES;

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn temp_dir(prefix: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("{prefix}-{}-{n}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_switchboard"))
}

fn write_fake_png(path: &Path) {
    let mut bytes = Vec::from(PNG_SIGNATURE);
    bytes.extend_from_slice(&[0x00, 0x00, 0x00, 0x0d, b'I', b'H', b'D', b'R']);
    fs::write(path, bytes).unwrap();
}

#[test]
fn design_pass_manifest_and_draft_issue_cli_faces() {
    let dir = temp_dir("sw-design-pass-cli");
    let scenes_dir = dir.join("scenes-out");
    fs::create_dir_all(&scenes_dir).unwrap();
    for &(view, _) in VIEW_FEATURES {
        write_fake_png(&scenes_dir.join(format!("{view}-populated.png")));
    }

    let man_out = bin()
        .args([
            "design-pass",
            "manifest",
            "--scenes-dir",
            scenes_dir.to_str().unwrap(),
            "--json",
        ])
        .output()
        .expect("run design-pass manifest");
    assert_eq!(man_out.status.code(), Some(0));
    let mv: Value = serde_json::from_slice(&man_out.stdout).unwrap();
    assert_eq!(mv["all_views_covered"], true);
    assert_eq!(mv["ready_for_owner_review"], true);

    let draft_path = dir.join("draft.json");
    fs::write(
        &draft_path,
        serde_json::to_string_pretty(&json!({
            "title": "Polish Waiting view action pill contrast",
            "summary": "Raise button border contrast on dark Astrolabe background.",
            "views": ["waiting"],
            "screenshots": ["waiting-populated.png"],
            "owner_approved": false
        }))
        .unwrap(),
    )
    .unwrap();

    let draft_out = bin()
        .args([
            "design-pass",
            "draft-issue",
            "--input",
            draft_path.to_str().unwrap(),
            "--scenes-dir",
            scenes_dir.to_str().unwrap(),
            "--json",
        ])
        .output()
        .expect("run design-pass draft-issue");
    assert_eq!(draft_out.status.code(), Some(0));
    let dv: Value = serde_json::from_slice(&draft_out.stdout).unwrap();
    assert_eq!(dv["labels"], json!(["design-pass", "feature:waiting"]));
    assert_eq!(dv["ready_to_file"], false);
    let _ = fs::remove_dir_all(&dir);
}
