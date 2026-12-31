//! Waves 29, 30, 32 CLI tests: `spec step`, `spec status`, `waiting answer`, and `score list`.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::Value;
use switchboard_core::runner::spec;
use switchboard_core::runner::state::{Halt, RunState, StateStore};

static SEQ: AtomicU64 = AtomicU64::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new(label: &str) -> Self {
        let n = SEQ.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("sb-cli-runner-{label}-{}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_switchboard"))
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn write_valid_clone(dir: &Path) {
    fs::create_dir_all(dir.join("roadmap/nodes")).unwrap();
    fs::write(dir.join("SPEC.md"), "# Demo Spec\n").unwrap();
    fs::write(
        dir.join("ROADMAP.md"),
        "# Roadmap: Demo\n\nUpdated: 2026-12-30\n\nfeatures:\n- demo: Demo feature (release: 1.0)\n\nnodes:\n- n1: Build core (feature: demo, type: build, size: easy, kind: pure-fn, after: none)\n",
    )
    .unwrap();
    fs::write(
        dir.join("roadmap/nodes/n1.json"),
        r#"{
  "id": "n1",
  "what": "Build core",
  "files_allowed": ["src/**"],
  "test_files": ["tests/core.rs"],
  "verify": [{"name": "test", "cmd": "true", "expect": "pass"}],
  "code_map_entries": ["n1: src/lib.rs"]
}"#,
    )
    .unwrap();
}

#[test]
fn spec_step_raises_agree_spec_and_waiting_answer_advances_and_syncs_approval() {
    let tmp = TempDir::new("agree");
    let data = tmp.path().join("data");
    let clone = tmp.path().join("clone");
    fs::create_dir_all(&data).unwrap();
    write_valid_clone(&clone);

    let step = bin()
        .env("SWITCHBOARD_DATA", &data)
        .args([
            "spec",
            "step",
            "--spec",
            "roadmap-run",
            "--unit",
            "demo-unit",
            "--repo-root",
            repo_root().to_str().unwrap(),
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(
        step.status.code(),
        Some(75),
        "stderr: {}",
        String::from_utf8_lossy(&step.stderr)
    );
    let sv: Value = serde_json::from_slice(&step.stdout).unwrap();
    assert_eq!(sv["last_report"]["status"], "not_now");
    assert_eq!(sv["state"], "idea");

    let answer = bin()
        .env("SWITCHBOARD_DATA", &data)
        .args([
            "waiting",
            "answer",
            "wi-1",
            "Approve",
            "--clone",
            clone.to_str().unwrap(),
            "--today",
            "2026-12-30",
            "--repo-root",
            repo_root().to_str().unwrap(),
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(
        answer.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&answer.stderr)
    );
    let av: Value = serde_json::from_slice(&answer.stdout).unwrap();
    assert_eq!(av["state"], "spec-agreed");
    assert!(av["approval_file"]
        .as_str()
        .unwrap_or("")
        .ends_with("SPEC.md"));

    let spec_md = fs::read_to_string(clone.join("SPEC.md")).unwrap();
    assert!(
        spec_md.contains("**Approved by me:** 2026-12-30"),
        "SPEC.md:\n{spec_md}"
    );
}

#[test]
fn spec_step_runs_lint_roadmap_and_approve_roadmap_end_to_end() {
    let tmp = TempDir::new("lint-approve");
    let data = tmp.path().join("data");
    let run_dir = data.join("runner").join("roadmap-run");
    let clone = tmp.path().join("clone");
    fs::create_dir_all(&run_dir).unwrap();
    write_valid_clone(&clone);

    let store = StateStore::new(&run_dir);
    store
        .save(&RunState::new("roadmap-run", "demo-u2", "roadmap-drafted"))
        .unwrap();

    let step = bin()
        .env("SWITCHBOARD_DATA", &data)
        .args([
            "spec",
            "step",
            "--spec",
            "roadmap-run",
            "--unit",
            "demo-u2",
            "--var",
            &format!("clone={}", clone.display()),
            "--max-steps",
            "2",
            "--repo-root",
            repo_root().to_str().unwrap(),
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(
        step.status.code(),
        Some(75),
        "stderr: {}",
        String::from_utf8_lossy(&step.stderr)
    );
    let sv: Value = serde_json::from_slice(&step.stdout).unwrap();
    assert_eq!(sv["state"], "roadmap-linted");
    assert_eq!(sv["steps_run"], 2);

    let answer = bin()
        .env("SWITCHBOARD_DATA", &data)
        .args([
            "waiting",
            "answer",
            "wi-1",
            "Approve",
            "--clone",
            clone.to_str().unwrap(),
            "--today",
            "2026-12-30",
            "--repo-root",
            repo_root().to_str().unwrap(),
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(
        answer.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&answer.stderr)
    );
    let av: Value = serde_json::from_slice(&answer.stdout).unwrap();
    assert_eq!(av["state"], "roadmap-approved");
    let roadmap_md = fs::read_to_string(clone.join("ROADMAP.md")).unwrap();
    assert!(
        roadmap_md.contains("Approved: 2026-12-30"),
        "ROADMAP.md:\n{roadmap_md}"
    );
}

#[test]
fn spec_step_dry_run_previews_and_rejects_unresolved_placeholders() {
    let tmp = TempDir::new("dry-run");
    let data = tmp.path().join("data");
    let run_dir = data.join("runner").join("roadmap-run");
    fs::create_dir_all(&run_dir).unwrap();
    StateStore::new(&run_dir)
        .save(&RunState::new("roadmap-run", "demo-u3", "roadmap-drafted"))
        .unwrap();

    let ok = bin()
        .env("SWITCHBOARD_DATA", &data)
        .args([
            "spec",
            "step",
            "--spec",
            "roadmap-run",
            "--unit",
            "demo-u3",
            "--var",
            "clone=/tmp/fake-clone",
            "--dry-run",
            "--repo-root",
            repo_root().to_str().unwrap(),
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(
        ok.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&ok.stderr)
    );
    let ov: Value = serde_json::from_slice(&ok.stdout).unwrap();
    assert_eq!(ov["dry_run"], true);
    assert_eq!(ov["step"], "lint-roadmap");
    assert_eq!(
        ov["command"],
        "switchboard roadmap lint /tmp/fake-clone --json"
    );

    // State must remain unchanged after dry-run.
    let saved = StateStore::new(&run_dir)
        .load("roadmap-run", "demo-u3")
        .unwrap()
        .unwrap();
    assert_eq!(saved.state, "roadmap-drafted");

    // Missing `<clone>` must fail closed with exit 1.
    let bad = bin()
        .env("SWITCHBOARD_DATA", &data)
        .args([
            "spec",
            "step",
            "--spec",
            "roadmap-run",
            "--unit",
            "demo-u3",
            "--dry-run",
            "--repo-root",
            repo_root().to_str().unwrap(),
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(bad.status.code(), Some(1));
}

#[test]
fn spec_status_reports_started_and_unstarted_units() {
    let tmp = TempDir::new("status");
    let data = tmp.path().join("data");
    fs::create_dir_all(&data).unwrap();

    let unstarted = bin()
        .env("SWITCHBOARD_DATA", &data)
        .args([
            "spec",
            "status",
            "--spec",
            "roadmap-run",
            "--unit",
            "new-unit",
            "--repo-root",
            repo_root().to_str().unwrap(),
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(unstarted.status.code(), Some(0));
    let uv: Value = serde_json::from_slice(&unstarted.stdout).unwrap();
    assert_eq!(uv["runs"][0]["started"], false);
    assert_eq!(uv["runs"][0]["state"], "idea");
    assert_eq!(uv["runs"][0]["next_step"], "agree-spec");

    let run_dir = data.join("runner").join("roadmap-run");
    StateStore::new(&run_dir)
        .save(&RunState::new("roadmap-run", "started-unit", "spec-agreed"))
        .unwrap();

    let started = bin()
        .env("SWITCHBOARD_DATA", &data)
        .args([
            "spec",
            "status",
            "--spec",
            "roadmap-run",
            "--repo-root",
            repo_root().to_str().unwrap(),
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(started.status.code(), Some(0));
    let sv: Value = serde_json::from_slice(&started.stdout).unwrap();
    assert_eq!(sv["runs"][0]["unit"], "started-unit");
    assert_eq!(sv["runs"][0]["started"], true);
    assert_eq!(sv["runs"][0]["state"], "spec-agreed");
}

#[test]
fn score_sample_persists_to_ledger_and_score_list_filters() {
    let tmp = TempDir::new("score-ledger");
    let data = tmp.path().join("data");
    let state = tmp.path().join("state");
    let runner_dir = data.join("runner");
    fs::create_dir_all(&runner_dir).unwrap();
    fs::create_dir_all(&state).unwrap();

    let loaded = spec::load(&repo_root().join("specs/roadmap-run.json")).unwrap();
    let terminal_state = loaded
        .states
        .iter()
        .find(|s| s.terminal)
        .expect("terminal state")
        .id
        .clone();

    let store = StateStore::new(&runner_dir);
    for idx in 0..40 {
        let mut st = RunState::new(
            "roadmap-run",
            &format!("example/demo#{idx}"),
            &terminal_state,
        );
        if idx % 2 == 0 {
            st.halt = Some(Halt::Fail);
        }
        store.save(&st).unwrap();
    }

    let first = bin()
        .env("SWITCHBOARD_DATA", &data)
        .env("SWITCHBOARD_STATE", &state)
        .args([
            "score",
            "sample",
            "--spec",
            "roadmap-run",
            "--repo-root",
            repo_root().to_str().unwrap(),
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(
        first.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&first.stderr)
    );
    let fv: Value = serde_json::from_slice(&first.stdout).unwrap();
    let first_count = fv["scores"].as_array().unwrap().len();
    assert!(first_count > 0);
    assert!(fv["ledger"]
        .as_str()
        .unwrap_or("")
        .ends_with("ratings.jsonl"));

    // Second run without --rescore skips already-scored runs.
    let second = bin()
        .env("SWITCHBOARD_DATA", &data)
        .env("SWITCHBOARD_STATE", &state)
        .args([
            "score",
            "sample",
            "--spec",
            "roadmap-run",
            "--repo-root",
            repo_root().to_str().unwrap(),
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(second.status.code(), Some(0));
    let sv: Value = serde_json::from_slice(&second.stdout).unwrap();
    assert_eq!(sv["scores"].as_array().unwrap().len(), 0);

    // With --rescore, runs are scored again.
    let rescore = bin()
        .env("SWITCHBOARD_DATA", &data)
        .env("SWITCHBOARD_STATE", &state)
        .args([
            "score",
            "sample",
            "--spec",
            "roadmap-run",
            "--repo-root",
            repo_root().to_str().unwrap(),
            "--rescore",
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(rescore.status.code(), Some(0));
    let rv: Value = serde_json::from_slice(&rescore.stdout).unwrap();
    assert_eq!(rv["scores"].as_array().unwrap().len(), first_count);

    // score list --spec roadmap-run --failed-only --json returns only failed rows.
    let listed = bin()
        .env("SWITCHBOARD_DATA", &data)
        .env("SWITCHBOARD_STATE", &state)
        .args([
            "score",
            "list",
            "--spec",
            "roadmap-run",
            "--failed-only",
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(listed.status.code(), Some(0));
    let lv: Value = serde_json::from_slice(&listed.stdout).unwrap();
    let rows = lv["scores"].as_array().unwrap();
    assert!(!rows.is_empty());
    assert!(rows
        .iter()
        .all(|r| r["passed"] == false && r["spec"] == "roadmap-run"));
}
