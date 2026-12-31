use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::json;
use switchboard_core::fleet::FleetBridge;
use switchboard_core::runner::engine::{
    interpolate_command, interpolate_words, BasicChecks, Engine, Outcome, StepContext, StepReport,
    StepRunner,
};
use switchboard_core::runner::spec::{self, Check, RunKind, Spec, Step};
use switchboard_core::runner::state::StateStore;
use switchboard_core::CoreError;

fn tmp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("sb-engine-ph-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn pipeline_echo_stub(dir: &Path) -> FleetBridge {
    let fleet_dir = dir.join("tools").join("fleet");
    fs::create_dir_all(&fleet_dir).unwrap();
    let script =
        "#!/usr/bin/env python3\nimport json, sys\nprint(json.dumps({'argv': sys.argv[1:]}))\n";
    fs::write(fleet_dir.join("fleet.py"), script).unwrap();
    FleetBridge::with_root(dir)
}

fn single_step_spec(home: &str, command: &str, check_expr: &str) -> Spec {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let mut spec = spec::load(&root.join("../../specs/roadmap-run.json")).unwrap();
    let mut s0 = spec.states[0].clone();
    s0.id = "start".into();
    s0.terminal = false;
    let mut s1 = s0.clone();
    s1.id = "done".into();
    s1.terminal = true;
    let mut s_fail = s0.clone();
    s_fail.id = "failed".into();

    let mut step = spec.steps[2].clone();
    step.id = "step-1".into();
    step.from_state = "start".into();
    step.to_state_ok = "done".into();
    step.to_state_fail = "failed".into();
    step.run.kind = RunKind::Command;
    step.run.home = home.into();
    step.run.command = command.into();
    step.done_when = vec![Check {
        check: check_expr.into(),
        exists: true,
    }];
    spec.states = vec![s0, s1, s_fail];
    spec.steps = vec![step];
    spec
}

struct RecordingRunner {
    seen_ctx: RefCell<Vec<StepContext>>,
}

impl StepRunner for RecordingRunner {
    fn run(&self, _step: &Step, _unit: &str) -> Result<Outcome, CoreError> {
        panic!("expected run_with_context");
    }

    fn run_with_context(
        &self,
        _step: &Step,
        _unit: &str,
        ctx: &StepContext,
    ) -> Result<Outcome, CoreError> {
        self.seen_ctx.borrow_mut().push(ctx.clone());
        Ok(Outcome::Exit {
            code: 0,
            json: Some(json!({"ok": true})),
        })
    }
}

#[test]
fn step_context_from_unit_extracts_repo_and_issue() {
    let ctx = StepContext::from_unit("owner/app#42");
    assert_eq!(ctx.get("unit"), Some("owner/app#42"));
    assert_eq!(ctx.get("repo"), Some("owner/app"));
    assert_eq!(ctx.get("issue"), Some("42"));

    let plain = StepContext::from_unit("bug-17");
    assert_eq!(plain.get("unit"), Some("bug-17"));
    assert_eq!(plain.get("repo"), None);
    assert_eq!(plain.get("issue"), None);
}

#[test]
fn interpolate_handles_dotted_names_spaces_and_ignores_operators() {
    let ctx = StepContext::from_unit("org/proj#9")
        .with("card.json", "/var/tmp/my card.json")
        .with("job.json", "jobs/9.json");

    let rendered = interpolate_command(
        "fleet run <job.json> --card <card.json> --repo <repo> --issue <issue> <= 10 <> < ok",
        &ctx,
    )
    .unwrap();
    assert_eq!(
        rendered,
        "fleet run jobs/9.json --card /var/tmp/my card.json --repo org/proj --issue 9 <= 10 <> < ok"
    );

    let words = interpolate_words(&["run", "<card.json>", "--unit=<unit>"], &ctx).unwrap();
    assert_eq!(
        words,
        vec![
            "run".to_string(),
            "/var/tmp/my card.json".to_string(),
            "--unit=org/proj#9".to_string()
        ]
    );
}

#[test]
fn pipeline_step_substitutes_unit_and_custom_placeholders_end_to_end() {
    let dir = tmp("echo");
    let bridge = pipeline_echo_stub(&dir);
    let store = StateStore::new(&dir.join("runs"));
    let runner = RecordingRunner {
        seen_ctx: RefCell::new(Vec::new()),
    };
    let spec = single_step_spec(
        "pipeline",
        "python3 -I tools/fleet/fleet.py pick --repo <repo> --issue <issue> --lane <lane> --json",
        "exit 0 and JSON .argv == [\"pick\", \"--repo\", \"acme/core\", \"--issue\", \"12\", \"--lane\", \"qwen\", \"--json\"]",
    );
    let engine = Engine {
        bridge: &bridge,
        runner: &runner,
        checks: &BasicChecks,
        store: &store,
    };
    let ctx = StepContext::new().with("lane", "qwen");
    let report = engine
        .step_with_context(&spec, "acme/core#12", &ctx)
        .unwrap();
    assert_eq!(
        report,
        StepReport::Done {
            step: "step-1".into(),
            state: "done".into(),
        }
    );
}

#[test]
fn missing_placeholder_fails_closed_without_corrupting_saved_state() {
    let dir = tmp("missing");
    let bridge = pipeline_echo_stub(&dir);
    let store = StateStore::new(&dir.join("runs"));
    let runner = RecordingRunner {
        seen_ctx: RefCell::new(Vec::new()),
    };
    let spec = single_step_spec(
        "pipeline",
        "python3 -I tools/fleet/fleet.py ghq add-batch <batch_file> --json",
        "exit 0",
    );
    let engine = Engine {
        bridge: &bridge,
        runner: &runner,
        checks: &BasicChecks,
        store: &store,
    };
    let err = engine
        .step_with_context(&spec, "acme/core#12", &StepContext::new())
        .unwrap_err();
    match err {
        CoreError::Parse(msg) => assert!(msg.contains("<batch_file>"), "{msg}"),
        other => panic!("expected Parse error, got {other:?}"),
    }
    assert_eq!(store.load(&spec.id, "acme/core#12").unwrap(), None);
}

#[test]
fn non_pipeline_step_forwards_merged_context_to_runner() {
    let dir = tmp("forward");
    let bridge = pipeline_echo_stub(&dir);
    let store = StateStore::new(&dir.join("runs"));
    let runner = RecordingRunner {
        seen_ctx: RefCell::new(Vec::new()),
    };
    let spec = single_step_spec(
        "switchboard",
        "switchboard roadmap lint <clone> --json",
        "exit 0 with JSON on stdout",
    );
    let engine = Engine {
        bridge: &bridge,
        runner: &runner,
        checks: &BasicChecks,
        store: &store,
    };
    let ctx = StepContext::new().with("clone", "/tmp/clone-a");
    let report = engine
        .step_with_context(&spec, "acme/core#99", &ctx)
        .unwrap();
    assert!(matches!(report, StepReport::Done { .. }));
    let seen = runner.seen_ctx.borrow();
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].get("repo"), Some("acme/core"));
    assert_eq!(seen[0].get("issue"), Some("99"));
    assert_eq!(seen[0].get("clone"), Some("/tmp/clone-a"));
}
