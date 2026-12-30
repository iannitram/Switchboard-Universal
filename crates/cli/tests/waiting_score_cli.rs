//! Wave 27 CLI tests: `switchboard waiting list [--json]` and `switchboard score sample`.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::{json, Value};
use switchboard_core::github::snapshot::{RepoSnapshot, SnapshotStore};
use switchboard_core::runner::spec;
use switchboard_core::runner::state::{Halt, RunState, StateStore};
use switchboard_core::runner::waiting::RunnerItems;

static SEQ: AtomicU64 = AtomicU64::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new(label: &str) -> Self {
        let n = SEQ.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("sb-wait-score-{label}-{}-{n}", std::process::id()));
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

#[test]
fn waiting_list_exits_75_when_empty_and_sorts_oldest_first_without_breaking_bare_waiting() {
    let tmp = TempDir::new("waiting");
    let data = tmp.path().join("data");
    fs::create_dir_all(&data).unwrap();

    // Empty runner items -> `waiting list --json` exits 75, while bare `waiting --json` exits 0!
    let wl_empty = bin()
        .env("SWITCHBOARD_DATA", &data)
        .args(["waiting", "list", "--json"])
        .output()
        .unwrap();
    assert_eq!(wl_empty.status.code(), Some(75));
    let wlv: Value = serde_json::from_slice(&wl_empty.stdout).unwrap();
    assert_eq!(wlv["items"], json!([]));

    SnapshotStore::new(&data)
        .save(&RepoSnapshot {
            repo: "example/demo".to_string(),
            read_at: 1_700_000_000,
            ..Default::default()
        })
        .unwrap();
    let bare = bin()
        .env("SWITCHBOARD_DATA", &data)
        .args(["waiting", "--json"])
        .output()
        .unwrap();
    assert_eq!(bare.status.code(), Some(0));

    // Seed two open runner items with opened=200 and opened=100 -> `waiting list` returns 100 first.
    let loaded = spec::load(&repo_root().join("specs/roadmap-run.json")).unwrap();
    let step = loaded
        .steps
        .iter()
        .find(|s| s.ask.is_some())
        .expect("step with ask");
    let ask = step.ask.as_ref().unwrap();
    let items = RunnerItems::new(&data);
    items.raise(&loaded, step, "unit-newer", ask, 200).unwrap();
    items.raise(&loaded, step, "unit-older", ask, 100).unwrap();

    let wl_full = bin()
        .env("SWITCHBOARD_DATA", &data)
        .args(["waiting", "list", "--json"])
        .output()
        .unwrap();
    assert_eq!(wl_full.status.code(), Some(0));
    let fv: Value = serde_json::from_slice(&wl_full.stdout).unwrap();
    let arr = fv["items"].as_array().unwrap();
    assert_eq!(arr.len(), 2);
    assert_eq!(arr[0]["unit"], "unit-older");
    assert_eq!(arr[1]["unit"], "unit-newer");
}

#[test]
fn score_sample_grades_finished_runs_and_raises_waiting_item_on_failed_rating() {
    let tmp = TempDir::new("score");
    let data = tmp.path().join("data");
    let runner_dir = data.join("runner");
    fs::create_dir_all(&runner_dir).unwrap();

    let loaded = spec::load(&repo_root().join("specs/roadmap-run.json")).unwrap();
    let terminal_state = loaded
        .states
        .iter()
        .find(|s| s.terminal)
        .expect("terminal state")
        .id
        .clone();

    // Save enough finished runs in `<data>/runner` so deterministic sampling hits >= 1 scorer,
    // including halted runs that receive the lowest label (< pass_threshold).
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

    let out = bin()
        .env("SWITCHBOARD_DATA", &data)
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
        out.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["spec"], "roadmap-run");
    let scores = v["scores"].as_array().unwrap();
    assert!(!scores.is_empty());

    // Every emitted score label must belong to that scorer's label list in roadmap-run.json.
    for row in scores {
        let scorer_id = row["scorer"].as_str().unwrap();
        let label = row["label"].as_str().unwrap();
        let scorer = loaded.scorers.iter().find(|s| s.id == scorer_id).unwrap();
        assert!(
            scorer.labels.iter().any(|l| l.label == label),
            "label `{label}` missing from scorer `{scorer_id}`"
        );
    }

    assert!(
        v["pr"].as_u64().is_some(),
        "failed ratings must propose a spec PR"
    );
    assert!(
        v["waiting"].is_object(),
        "failed ratings must raise owner-merges-spec-diff"
    );

    // And `switchboard waiting list --json` now exits 0 and lists the raised spec-diff item!
    let wl = bin()
        .env("SWITCHBOARD_DATA", &data)
        .args(["waiting", "list", "--json"])
        .output()
        .unwrap();
    assert_eq!(wl.status.code(), Some(0));
    let wlv: Value = serde_json::from_slice(&wl.stdout).unwrap();
    assert_eq!(wlv["items"][0]["step"], "owner-merges-spec-diff");
}
