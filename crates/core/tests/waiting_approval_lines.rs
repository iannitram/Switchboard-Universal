use std::fs;
use std::path::PathBuf;

use switchboard_core::runner::waiting::{sync_approval_line, WaitingItem};
use switchboard_core::CoreError;

fn tmp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("sb-approval-lines-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn item(step: &str, answer: Option<&str>) -> WaitingItem {
    WaitingItem {
        id: "wi-1".into(),
        spec: "roadmap-run".into(),
        step: step.into(),
        unit: "acme/app".into(),
        needs: "approve".into(),
        why: "gate".into(),
        choices: vec!["Approve".into(), "Send back".into()],
        recommended: "Approve".into(),
        opened: 100,
        answer: answer.map(str::to_string),
        answered: answer.map(|_| 200),
    }
}

#[test]
fn agree_spec_inserts_updates_and_removes_approved_by_me_line() {
    let clone = tmp("spec");
    let spec_md = clone.join("SPEC.md");
    fs::write(&spec_md, "# Spec: Acme\n\n## Regions\n\nDetails.\n").unwrap();

    let out = sync_approval_line(&clone, &item("agree-spec", Some("Approve")), "2026-12-30")
        .unwrap()
        .unwrap();
    assert_eq!(out, spec_md);
    let text = fs::read_to_string(&spec_md).unwrap();
    assert!(
        text.lines().any(|l| l == "**Approved by me:** 2026-12-30"),
        "{text}"
    );

    // Re-dating updates in place without duplicating the line.
    sync_approval_line(&clone, &item("agree-spec", Some("Approve")), "2026-12-31").unwrap();
    let text2 = fs::read_to_string(&spec_md).unwrap();
    assert_eq!(text2.matches("**Approved by me:**").count(), 1);
    assert!(text2.contains("**Approved by me:** 2026-12-31"));

    // Non-Approve removes the approval line.
    sync_approval_line(
        &clone,
        &item("agree-spec", Some("Needs changes")),
        "2026-12-31",
    )
    .unwrap();
    let text3 = fs::read_to_string(&spec_md).unwrap();
    assert!(!text3.contains("**Approved by me:**"));
}

#[test]
fn approve_roadmap_inserts_after_updated_and_removes_on_send_back() {
    let clone = tmp("roadmap");
    let rm = clone.join("ROADMAP.md");
    fs::write(
        &rm,
        "# Roadmap: Acme\n\nUpdated: 2026-12-30\n\nfeatures:\n- core: Core (release: 1.0)\n",
    )
    .unwrap();

    sync_approval_line(
        &clone,
        &item("approve-roadmap", Some("Approve")),
        "2026-12-30",
    )
    .unwrap();
    let text = fs::read_to_string(&rm).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    let upd_idx = lines
        .iter()
        .position(|l| *l == "Updated: 2026-12-30")
        .unwrap();
    assert_eq!(lines[upd_idx + 1], "Approved: 2026-12-30");

    sync_approval_line(
        &clone,
        &item("approve-roadmap", Some("Send back")),
        "2026-12-30",
    )
    .unwrap();
    let cleared = fs::read_to_string(&rm).unwrap();
    assert!(!cleared.contains("Approved:"));
}

#[test]
fn non_approval_step_and_invalid_inputs_behave_cleanly() {
    let clone = tmp("other");
    assert_eq!(
        sync_approval_line(
            &clone,
            &item("owner-rules-on-parked", Some("Keep parked")),
            "2026-12-30"
        )
        .unwrap(),
        None
    );

    assert!(matches!(
        sync_approval_line(&clone, &item("agree-spec", None), "2026-12-30"),
        Err(CoreError::Parse(_))
    ));
    assert!(matches!(
        sync_approval_line(&clone, &item("agree-spec", Some("Approve")), "2026-13-01"),
        Err(CoreError::Parse(_))
    ));
}
