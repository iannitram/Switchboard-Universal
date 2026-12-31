use std::path::PathBuf;
use std::sync::Mutex;

use switchboard_core::joblog;
use switchboard_core::runner::score::{
    score_sample_into_store, Grader, ScoreRow, ScoreStore, SpecProposer,
};
use switchboard_core::runner::spec::{self, Scorer, Spec};
use switchboard_core::runner::state::RunState;
use switchboard_core::runner::waiting::RunnerItems;
use switchboard_core::CoreError;

fn tmp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("sb-score-ledger-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

struct StubGrader {
    calls: Mutex<usize>,
    fail_prefix: String,
}

impl Grader for StubGrader {
    fn grade(
        &self,
        _spec: &Spec,
        run: &RunState,
        _scorer: &Scorer,
    ) -> Result<(String, f64), CoreError> {
        *self.calls.lock().unwrap() += 1;
        if run.unit.starts_with(&self.fail_prefix) {
            Ok(("missed-root-cause".into(), 0.25))
        } else {
            Ok(("good".into(), 1.0))
        }
    }
}

struct StubProposer {
    prs: Mutex<Vec<usize>>,
}

impl SpecProposer for StubProposer {
    fn open_spec_pr(&self, _spec: &Spec, failed: &[ScoreRow]) -> Result<u64, CoreError> {
        let mut prs = self.prs.lock().unwrap();
        prs.push(failed.len());
        Ok(900 + prs.len() as u64)
    }
}

fn spec_full_sample() -> Spec {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../specs/roadmap-run.json");
    let mut spec = spec::load(&path).unwrap();
    for s in &mut spec.scorers {
        s.sample_rate = 1.0;
    }
    spec
}

#[test]
fn score_store_persists_and_deduplicates_unless_rescore() {
    let dir = tmp("dedup");
    let spec = spec_full_sample();
    let store = ScoreStore::new(&dir);
    let waiting = RunnerItems::new(&dir);
    let grader = StubGrader {
        calls: Mutex::new(0),
        fail_prefix: "never-".into(),
    };
    let proposer = StubProposer {
        prs: Mutex::new(Vec::new()),
    };
    let runs = vec![RunState::new(&spec.id, "owner/repo#7", "done")];

    assert_eq!(
        store.path(),
        dir.join("ledger").join("ratings.jsonl").as_path()
    );

    let first = score_sample_into_store(
        &spec, &runs, &grader, &proposer, &waiting, &store, false, 100,
    )
    .unwrap();
    assert_eq!(first.rows.len(), spec.scorers.len());
    assert_eq!(*grader.calls.lock().unwrap(), spec.scorers.len());

    // Second call with rescore=false skips already-scored pairs.
    let second = score_sample_into_store(
        &spec, &runs, &grader, &proposer, &waiting, &store, false, 200,
    )
    .unwrap();
    assert!(second.rows.is_empty());
    assert_eq!(*grader.calls.lock().unwrap(), spec.scorers.len());

    // Third call with rescore=true grades again and appends new rows.
    let third = score_sample_into_store(
        &spec, &runs, &grader, &proposer, &waiting, &store, true, 300,
    )
    .unwrap();
    assert_eq!(third.rows.len(), spec.scorers.len());
    assert_eq!(store.read_all().unwrap().len(), 2 * spec.scorers.len());
}

#[test]
fn ratings_jsonl_is_compatible_with_joblog_reader() {
    let dir = tmp("joblog");
    let state_dir = dir.join("state");
    let pipeline_root = dir.join("pipeline");
    std::fs::create_dir_all(state_dir.join("ledger")).unwrap();
    std::fs::write(
        state_dir.join("ledger").join("jobs.jsonl"),
        serde_json::json!({
            "event": "end",
            "id": "owner/repo#7",
            "outcome": "merged"
        })
        .to_string()
            + "\n",
    )
    .unwrap();

    let store = ScoreStore::new(&state_dir);
    store
        .append_rows(
            &[ScoreRow {
                unit: "owner/repo#7".into(),
                spec: "roadmap-run".into(),
                scorer: "quality".into(),
                label: "good".into(),
                score: 1.0,
                passed: true,
            }],
            500,
        )
        .unwrap();

    let files = joblog::ledger_files(&pipeline_root, &state_dir);
    let events = joblog::read_ledger(&files).unwrap();
    let rows = joblog::read_all(&events, &[]);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].id.as_deref(), Some("owner/repo#7"));
    assert_eq!(rows[0].rating.as_deref(), Some("good"));
}

#[test]
fn failed_scores_open_one_spec_pr_and_waiting_item() {
    let dir = tmp("failed");
    let spec = spec_full_sample();
    let store = ScoreStore::new(&dir);
    let waiting = RunnerItems::new(&dir);
    let grader = StubGrader {
        calls: Mutex::new(0),
        fail_prefix: "bad/".into(),
    };
    let proposer = StubProposer {
        prs: Mutex::new(Vec::new()),
    };
    let runs = vec![RunState::new(&spec.id, "bad/repo#1", "done")];

    let report = score_sample_into_store(
        &spec, &runs, &grader, &proposer, &waiting, &store, false, 600,
    )
    .unwrap();
    assert_eq!(report.pr, Some(901));
    assert_eq!(report.failed.len(), spec.scorers.len());
    let items = waiting.list().unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].step, "owner-merges-spec-diff");
    assert_eq!(items[0].unit, "pr#901");
}
