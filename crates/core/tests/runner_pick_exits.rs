//! Wave 27 tests: `FleetBridge::run_outcome` and `Engine::step` preserve `fleet pick` exit
//! codes `0`, `3` (`split`), `4` (`leave`), `5` (`wait`), and `75` (`NotNow`) with JSON intact.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::json;
use switchboard_core::error::CoreError;
use switchboard_core::fleet::FleetBridge;
use switchboard_core::runner::engine::{Checker, Engine, Outcome, StepReport, StepRunner};
use switchboard_core::runner::spec::{self, Check, Step};
use switchboard_core::runner::state::{RunState, StateStore};

static SEQ: AtomicU64 = AtomicU64::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new(label: &str) -> Self {
        let n = SEQ.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("sb-pick-exits-{label}-{}-{n}", std::process::id()));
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

fn make_pick_stub(root: &Path) -> FleetBridge {
    let fleet_dir = root.join("tools").join("fleet");
    fs::create_dir_all(&fleet_dir).unwrap();
    let script = fleet_dir.join("fleet.py");
    fs::write(
        &script,
        r#"import json, os, sys
mode = os.environ.get("PICK_MODE", "0")
if mode == "0":
    print(json.dumps({"answer": "run", "lane": "qwen-local"}))
    sys.exit(0)
elif mode == "3":
    print(json.dumps({"answer": "split", "reason": "too_large"}))
    sys.exit(3)
elif mode == "4":
    print(json.dumps({"answer": "leave", "reason": "wrong_machine"}))
    sys.exit(4)
elif mode == "5":
    print(json.dumps({"answer": "wait", "reason": "busy"}))
    sys.exit(5)
elif mode == "75":
    print(json.dumps({"answer": "not_now"}))
    sys.exit(75)
elif mode == "bad0":
    print("not-json-at-all")
    sys.exit(0)
"#,
    )
    .unwrap();
    FleetBridge::with_root(root)
}

#[test]
fn run_outcome_preserves_json_on_pick_refusal_exits_and_rejects_bad_json_on_zero() {
    let tmp = TempDir::new("bridge");
    let base = make_pick_stub(tmp.path());

    let (code0, j0) = base
        .clone()
        .with_env("PICK_MODE", "0")
        .run_outcome(&["pick", "owner/demo#1"])
        .unwrap();
    assert_eq!(code0, Some(0));
    assert_eq!(j0, Some(json!({"answer": "run", "lane": "qwen-local"})));

    for (mode, expected_code, expected_answer) in [
        ("3", 3, "split"),
        ("4", 4, "leave"),
        ("5", 5, "wait"),
        ("75", 75, "not_now"),
    ] {
        let (code, payload) = base
            .clone()
            .with_env("PICK_MODE", mode)
            .run_outcome(&["pick", "owner/demo#1"])
            .unwrap();
        assert_eq!(code, Some(expected_code));
        assert_eq!(payload.unwrap()["answer"], expected_answer);
    }

    let bad = base
        .with_env("PICK_MODE", "bad0")
        .run_outcome(&["pick", "owner/demo#1"]);
    assert!(
        bad.is_err(),
        "exit 0 with non-JSON stdout must stay BadJson"
    );
}

struct NoopRunner;
impl StepRunner for NoopRunner {
    fn run(&self, _step: &Step, _unit: &str) -> Result<Outcome, CoreError> {
        Ok(Outcome::NotNow)
    }
}

struct CaptureChecker {
    seen: std::sync::Mutex<Vec<Outcome>>,
}

impl Checker for CaptureChecker {
    fn holds(&self, _check: &Check, outcome: &Outcome) -> bool {
        self.seen.lock().unwrap().push(outcome.clone());
        matches!(outcome, Outcome::Exit { code: 0, .. })
    }
}

#[test]
fn engine_passes_pick_exit_3_4_5_json_to_checker_and_treats_75_as_not_now() {
    let tmp = TempDir::new("engine");
    let base = make_pick_stub(tmp.path());
    let spec_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../specs/roadmap-run.json");
    let loaded = spec::load(&spec_path).unwrap();
    let pick_step = loaded
        .steps
        .iter()
        .find(|s| s.id == "pick-model")
        .expect("pick-model step");
    let from_state = pick_step.from_state.clone();
    let fail_state = pick_step.to_state_fail.clone();
    let store = StateStore::new(&tmp.path().join("state"));

    // Exit 75 -> StepReport::NotNow without advancing state.
    store
        .save(&RunState::new(&loaded.id, "u75", &from_state))
        .unwrap();
    let checker75 = CaptureChecker {
        seen: std::sync::Mutex::new(Vec::new()),
    };
    let bridge75 = base.clone().with_env("PICK_MODE", "75");
    let eng75 = Engine {
        runner: &NoopRunner,
        checks: &checker75,
        store: &store,
        bridge: &bridge75,
    };
    assert_eq!(eng75.step(&loaded, "u75").unwrap(), StepReport::NotNow);
    assert!(checker75.seen.lock().unwrap().is_empty());

    // Exits 3, 4, 5 -> Outcome::Exit { code, json: Some(...) } reaches Checker and transitions to to_state_fail!
    for (mode, code, answer) in [("3", 3, "split"), ("4", 4, "leave"), ("5", 5, "wait")] {
        let unit_id = format!("u{code}");
        store
            .save(&RunState::new(&loaded.id, &unit_id, &from_state))
            .unwrap();
        let checker = CaptureChecker {
            seen: std::sync::Mutex::new(Vec::new()),
        };
        let bridge = base.clone().with_env("PICK_MODE", mode);
        let eng = Engine {
            runner: &NoopRunner,
            checks: &checker,
            store: &store,
            bridge: &bridge,
        };
        let rep = eng.step(&loaded, &unit_id).unwrap();
        match rep {
            StepReport::Retry { state, .. } | StepReport::Halted { state, .. } => {
                assert_eq!(state, fail_state);
            }
            other => panic!("unexpected step report: {other:?}"),
        }
        let seen = checker.seen.lock().unwrap();
        assert_eq!(seen.len(), 1);
        match &seen[0] {
            Outcome::Exit {
                code: got_code,
                json: Some(val),
            } => {
                assert_eq!(*got_code, code);
                assert_eq!(val["answer"], answer);
            }
            other => panic!("unexpected outcome: {other:?}"),
        }
    }
}
