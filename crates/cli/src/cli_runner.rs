//! `switchboard spec <status|step>`: inspect and advance workflow runs (Wave 32).

use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use serde_json::{json, Value};
use switchboard_core::clock::{Clock, SystemClock};
use switchboard_core::error::{CoreError, ErrorBody, ErrorCode};
use switchboard_core::fleet::FleetBridge;
use switchboard_core::runner::engine::{
    interpolate_command, interpolate_words, BasicChecks, Checker, Engine, Outcome, StepContext,
    StepReport, StepRunner,
};
use switchboard_core::runner::spec::{self, Check, Spec, Step};
use switchboard_core::runner::state::{RunState, StateStore};
use switchboard_core::runner::waiting::{OwnerSteps, RunnerItems};

use super::cli_roadmap::data_dir;
use super::cli_score::{load_runs_for_spec, resolve_spec_path};

const NOT_NOW_EXIT: u8 = 75;
const MAX_STEPS_LIMIT: usize = 64;

/// Intercept `switchboard spec <status|step> ...`.
///
/// `switchboard spec validate ...` and bare `switchboard spec` return `None` so `cli::run`
/// continues to handle them untouched.
pub fn command(argv: &[String]) -> Option<ExitCode> {
    if argv.first().map(String::as_str) == Some("help")
        || argv
            .iter()
            .any(|w| matches!(w.as_str(), "--help" | "-h" | "--version" | "-V"))
    {
        return None;
    }
    let mut words: Vec<&str> = Vec::new();
    let mut want_json = false;
    let mut role_missing = false;
    let mut i = 0;
    while i < argv.len() {
        match argv[i].as_str() {
            "--json" => want_json = true,
            "--role" => {
                match argv.get(i + 1) {
                    Some(val) if !val.starts_with("--") => {}
                    _ => role_missing = true,
                }
                i += 2;
                continue;
            }
            w if w.starts_with("--role=") => {
                if w["--role=".len()..].is_empty() {
                    role_missing = true;
                }
            }
            w => words.push(w),
        }
        i += 1;
    }
    if words.first().copied() != Some("spec") {
        return None;
    }
    match words.get(1).copied() {
        Some("status") => {
            if role_missing {
                return Some(usage_err(want_json, "switchboard: --role needs a value"));
            }
            Some(cmd_status(&words[2..], want_json))
        }
        Some("step") => {
            if role_missing {
                return Some(usage_err(want_json, "switchboard: --role needs a value"));
            }
            Some(cmd_step(&words[2..], want_json))
        }
        _ => None,
    }
}

fn cmd_status(args: &[&str], want_json: bool) -> ExitCode {
    const USAGE: &str = "usage: switchboard spec status --spec <id|path> [--unit <unit>] [--run-dir <dir>] [--repo-root <dir>] [--json]";

    let mut spec_arg: Option<&str> = None;
    let mut unit_filter: Option<&str> = None;
    let mut run_dir_opt: Option<&str> = None;
    let mut repo_root: Option<&str> = None;

    let mut i = 0;
    while i < args.len() {
        match args[i] {
            "--spec" => {
                let Some(val) = args.get(i + 1).copied().filter(|v| !v.starts_with("--")) else {
                    return usage_err(want_json, "switchboard spec status: `--spec` needs a value");
                };
                spec_arg = Some(val);
                i += 2;
                continue;
            }
            "--unit" => {
                let Some(val) = args.get(i + 1).copied().filter(|v| !v.starts_with("--")) else {
                    return usage_err(want_json, "switchboard spec status: `--unit` needs a value");
                };
                unit_filter = Some(val);
                i += 2;
                continue;
            }
            "--run-dir" => {
                let Some(val) = args.get(i + 1).copied().filter(|v| !v.starts_with("--")) else {
                    return usage_err(
                        want_json,
                        "switchboard spec status: `--run-dir` needs a value",
                    );
                };
                run_dir_opt = Some(val);
                i += 2;
                continue;
            }
            "--repo-root" => {
                let Some(val) = args.get(i + 1).copied().filter(|v| !v.starts_with("--")) else {
                    return usage_err(
                        want_json,
                        "switchboard spec status: `--repo-root` needs a value",
                    );
                };
                repo_root = Some(val);
                i += 2;
                continue;
            }
            other if other.starts_with('-') => {
                return usage_err(
                    want_json,
                    &format!("switchboard spec status: unknown flag `{other}`"),
                );
            }
            other => {
                return usage_err(
                    want_json,
                    &format!("switchboard spec status: unexpected argument `{other}`"),
                );
            }
        }
    }

    let Some(spec_arg) = spec_arg else {
        return usage_err(want_json, USAGE);
    };

    let spec_path = resolve_spec_path(spec_arg, repo_root);
    let loaded_spec = match spec::load(&spec_path) {
        Ok(s) => s,
        Err(err) => return core_err(want_json, &err),
    };

    let data = data_dir();
    let runs: Vec<RunState> = if let Some(run_dir) = run_dir_opt {
        let dir = Path::new(run_dir);
        if let Some(unit) = unit_filter {
            match StateStore::new(dir).load(&loaded_spec.id, unit) {
                Ok(Some(state)) => vec![state],
                Ok(None) => Vec::new(),
                Err(err) => return core_err(want_json, &err),
            }
        } else {
            match scan_run_dir(dir, &loaded_spec.id) {
                Ok(list) => list,
                Err(err) => return core_err(want_json, &err),
            }
        }
    } else {
        match load_runs_for_spec(&data, &loaded_spec.id) {
            Ok(list) => {
                if let Some(unit) = unit_filter {
                    list.into_iter().filter(|r| r.unit == unit).collect()
                } else {
                    list
                }
            }
            Err(err) => return core_err(want_json, &err),
        }
    };

    let open_waiting = match RunnerItems::new(&data).list() {
        Ok(list) => list
            .into_iter()
            .filter(|item| {
                item.spec == loaded_spec.id && unit_filter.is_none_or(|u| item.unit == u)
            })
            .collect::<Vec<_>>(),
        Err(err) => return core_err(want_json, &err),
    };

    let mut run_views: Vec<Value> = runs
        .iter()
        .map(|run| run_view_json(&loaded_spec, run, true))
        .collect();

    if let Some(unit) = unit_filter {
        if runs.is_empty() {
            let first_state = loaded_spec
                .states
                .first()
                .map(|s| s.id.as_str())
                .unwrap_or("");
            let synthetic = RunState::new(&loaded_spec.id, unit, first_state);
            let mut view = run_view_json(&loaded_spec, &synthetic, false);
            if let Some(obj) = view.as_object_mut() {
                obj.insert("open_waiting".into(), json!(open_waiting));
            }
            run_views.push(view);
        }
    }

    if want_json {
        print_json(&json!({
            "spec": loaded_spec.id,
            "runs": run_views,
            "waiting": open_waiting,
        }));
    } else if run_views.is_empty() {
        println!("{}: no runs recorded", loaded_spec.id);
    } else {
        for view in &run_views {
            let unit = view["unit"].as_str().unwrap_or("");
            let state = view["state"].as_str().unwrap_or("");
            let next = view["next_step"].as_str().unwrap_or("none");
            let started = if view["started"].as_bool().unwrap_or(false) {
                "started"
            } else {
                "unstarted"
            };
            println!("{unit} | {state} | {started} | next: {next}");
        }
    }
    ExitCode::SUCCESS
}

fn run_view_json(spec: &Spec, run: &RunState, started: bool) -> Value {
    let terminal = spec.states.iter().any(|s| s.id == run.state && s.terminal);
    let next_step = if run.halt.is_some() || terminal {
        None
    } else {
        next_step_for(spec, run).map(|s| s.id.as_str())
    };
    json!({
        "unit": run.unit,
        "started": started,
        "state": run.state,
        "terminal": terminal,
        "next_step": next_step,
        "retry_step": run.retry_step,
        "halt": run.halt,
        "failures": run.failures,
        "last_step": run.last_step,
        "last": run.last,
        "note": run.note,
    })
}

fn next_step_for<'a>(spec: &'a Spec, run: &RunState) -> Option<&'a Step> {
    if run.halt.is_some() {
        return None;
    }
    match &run.retry_step {
        Some(id) => spec.steps.iter().find(|s| &s.id == id),
        None => spec.steps.iter().find(|s| s.from_state == run.state),
    }
}

fn scan_run_dir(dir: &Path, spec_id: &str) -> Result<Vec<RunState>, CoreError> {
    if !dir.is_dir() {
        return Ok(Vec::new());
    }
    let mut by_unit: BTreeMap<String, RunState> = BTreeMap::new();
    let entries =
        fs::read_dir(dir).map_err(|e| CoreError::Io(format!("{}: {e}", dir.display())))?;
    let mut paths: Vec<PathBuf> = Vec::new();
    for entry in entries {
        let path = entry
            .map_err(|e| CoreError::Io(format!("{}: {e}", dir.display())))?
            .path();
        if path.extension().and_then(|x| x.to_str()) == Some("json") {
            paths.push(path);
        }
    }
    paths.sort();
    for path in paths {
        let text = fs::read_to_string(&path)
            .map_err(|e| CoreError::Io(format!("{}: {e}", path.display())))?;
        let state: RunState = serde_json::from_str(&text)
            .map_err(|e| CoreError::Parse(format!("{}: {e}", path.display())))?;
        if state.spec == spec_id {
            by_unit.insert(state.unit.clone(), state);
        }
    }
    Ok(by_unit.into_values().collect())
}

fn cmd_step(args: &[&str], want_json: bool) -> ExitCode {
    const USAGE: &str = "usage: switchboard spec step --spec <id|path> --unit <unit> [--var <key=value>...] [--max-steps <n>] [--run-dir <dir>] [--repo-root <dir>] [--dry-run] [--json]";

    let mut spec_arg: Option<&str> = None;
    let mut unit_arg: Option<&str> = None;
    let mut vars: Vec<(String, String)> = Vec::new();
    let mut max_steps: usize = 1;
    let mut run_dir_opt: Option<&str> = None;
    let mut repo_root: Option<&str> = None;
    let mut dry_run = false;

    let mut i = 0;
    while i < args.len() {
        match args[i] {
            "--spec" => {
                let Some(val) = args.get(i + 1).copied().filter(|v| !v.starts_with("--")) else {
                    return usage_err(want_json, "switchboard spec step: `--spec` needs a value");
                };
                spec_arg = Some(val);
                i += 2;
                continue;
            }
            "--unit" => {
                let Some(val) = args.get(i + 1).copied().filter(|v| !v.starts_with("--")) else {
                    return usage_err(want_json, "switchboard spec step: `--unit` needs a value");
                };
                unit_arg = Some(val);
                i += 2;
                continue;
            }
            "--var" => {
                let Some(val) = args.get(i + 1).copied().filter(|v| !v.starts_with("--")) else {
                    return usage_err(
                        want_json,
                        "switchboard spec step: `--var` needs a key=value",
                    );
                };
                let Some((k, v)) = val.split_once('=') else {
                    return usage_err(
                        want_json,
                        &format!("switchboard spec step: `--var` must be key=value, got `{val}`"),
                    );
                };
                if k.trim().is_empty() {
                    return usage_err(
                        want_json,
                        &format!("switchboard spec step: `--var` key cannot be empty in `{val}`"),
                    );
                }
                vars.push((k.trim().to_string(), v.to_string()));
                i += 2;
                continue;
            }
            "--max-steps" => {
                let Some(val) = args.get(i + 1).copied().filter(|v| !v.starts_with("--")) else {
                    return usage_err(
                        want_json,
                        "switchboard spec step: `--max-steps` needs a number",
                    );
                };
                match val.parse::<usize>() {
                    Ok(n) if (1..=MAX_STEPS_LIMIT).contains(&n) => max_steps = n,
                    _ => {
                        return usage_err(
                            want_json,
                            &format!(
                                "switchboard spec step: `--max-steps` must be between 1 and {MAX_STEPS_LIMIT}, got `{val}`"
                            ),
                        );
                    }
                }
                i += 2;
                continue;
            }
            "--run-dir" => {
                let Some(val) = args.get(i + 1).copied().filter(|v| !v.starts_with("--")) else {
                    return usage_err(
                        want_json,
                        "switchboard spec step: `--run-dir` needs a value",
                    );
                };
                run_dir_opt = Some(val);
                i += 2;
                continue;
            }
            "--repo-root" => {
                let Some(val) = args.get(i + 1).copied().filter(|v| !v.starts_with("--")) else {
                    return usage_err(
                        want_json,
                        "switchboard spec step: `--repo-root` needs a value",
                    );
                };
                repo_root = Some(val);
                i += 2;
                continue;
            }
            "--dry-run" => dry_run = true,
            other if other.starts_with('-') => {
                return usage_err(
                    want_json,
                    &format!("switchboard spec step: unknown flag `{other}`"),
                );
            }
            other => {
                return usage_err(
                    want_json,
                    &format!("switchboard spec step: unexpected argument `{other}`"),
                );
            }
        }
        i += 1;
    }

    let (Some(spec_arg), Some(unit)) = (spec_arg, unit_arg) else {
        return usage_err(want_json, USAGE);
    };

    let spec_path = resolve_spec_path(spec_arg, repo_root);
    let loaded_spec = match spec::load(&spec_path) {
        Ok(s) => s,
        Err(err) => return core_err(want_json, &err),
    };

    let mut ctx = StepContext::from_unit(unit);
    for (k, v) in vars {
        ctx.insert(k, v);
    }

    let data = data_dir();
    let store_dir = resolve_run_store_dir(&data, &loaded_spec.id, unit, run_dir_opt);
    let store = StateStore::new(&store_dir);

    let current_run = match store.load(&loaded_spec.id, unit) {
        Ok(Some(run)) => run,
        Ok(None) => {
            let Some(first) = loaded_spec.states.first() else {
                return core_err(
                    want_json,
                    &CoreError::Parse(format!("spec {}: no states", loaded_spec.id)),
                );
            };
            RunState::new(&loaded_spec.id, unit, &first.id)
        }
        Err(err) => return core_err(want_json, &err),
    };

    if dry_run {
        let next = next_step_for(&loaded_spec, &current_run);
        let (step_id, actor, home, command) = match next {
            Some(step) => {
                let interpolated = if step.run.command.trim().is_empty() {
                    None
                } else {
                    match interpolate_command(&step.run.command, &ctx) {
                        Ok(cmd) => Some(cmd),
                        Err(err) => return core_err(want_json, &err),
                    }
                };
                (
                    Some(step.id.as_str()),
                    Some(format!("{:?}", step.actor).to_lowercase()),
                    Some(step.run.home.as_str()),
                    interpolated,
                )
            }
            None => (None, None, None, None),
        };
        if want_json {
            print_json(&json!({
                "dry_run": true,
                "spec": loaded_spec.id,
                "unit": unit,
                "state": current_run.state,
                "step": step_id,
                "actor": actor,
                "home": home,
                "command": command,
            }));
        } else if let Some(id) = step_id {
            let cmd_text = command.as_deref().unwrap_or("(no command)");
            println!(
                "dry-run {unit}: {id} from {} -> {cmd_text}",
                current_run.state
            );
        } else {
            println!("dry-run {unit}: idle at {}", current_run.state);
        }
        return ExitCode::SUCCESS;
    }

    let pipeline_env = env::var_os("SWITCHBOARD_PIPELINE")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from);
    let bridge = match &pipeline_env {
        Some(dir) => FleetBridge::new(dir),
        None => FleetBridge::with_root(Path::new(".")),
    };
    let has_pipeline = pipeline_env.is_some() || Path::new("tools/fleet/fleet.py").is_file();

    let exe = match env::current_exe() {
        Ok(p) => p,
        Err(e) => return core_err(want_json, &CoreError::Io(format!("current_exe: {e}"))),
    };

    let waiting = RunnerItems::new(&data);
    let inner = LocalSwitchboardRunner { exe };
    let owner_steps = OwnerSteps {
        spec: &loaded_spec,
        items: &waiting,
        now: SystemClock.now(),
        inner: &inner,
    };
    let engine = Engine {
        bridge: &bridge,
        runner: &owner_steps,
        checks: &SpecStepChecks,
        store: &store,
    };

    let mut history: Vec<StepReport> = Vec::new();
    for _ in 0..max_steps {
        let preview_run = match store.load(&loaded_spec.id, unit) {
            Ok(Some(r)) => r,
            Ok(None) => current_run.clone(),
            Err(err) => return core_err(want_json, &err),
        };
        if let Some(next) = next_step_for(&loaded_spec, &preview_run) {
            if next.run.home == "pipeline" && !next.run.command.trim().is_empty() && !has_pipeline {
                return core_err(want_json, &CoreError::MissingPath("SWITCHBOARD_PIPELINE"));
            }
        }

        let report = match engine.step_with_context(&loaded_spec, unit, &ctx) {
            Ok(r) => r,
            Err(err) => return core_err(want_json, &err),
        };
        let stop = matches!(
            report,
            StepReport::Idle | StepReport::NotNow | StepReport::Halted { .. }
        );
        history.push(report);
        if stop {
            break;
        }
    }

    let final_state = match store.load(&loaded_spec.id, unit) {
        Ok(Some(r)) => Some(r.state),
        Ok(None) => None,
        Err(err) => return core_err(want_json, &err),
    };
    let last_report = history.last().cloned().unwrap_or(StepReport::Idle);
    let last_report_json = step_report_json(&last_report);
    let exit_code = match &last_report {
        StepReport::NotNow => ExitCode::from(NOT_NOW_EXIT),
        StepReport::Halted { .. } => ExitCode::from(1),
        StepReport::Done { .. } | StepReport::Idle | StepReport::Retry { .. } => ExitCode::SUCCESS,
    };

    if want_json {
        print_json(&json!({
            "spec": loaded_spec.id,
            "unit": unit,
            "steps_run": history.len(),
            "last_report": last_report_json,
            "state": final_state,
        }));
    } else {
        let state_label = final_state.as_deref().unwrap_or("unknown");
        match &last_report {
            StepReport::Idle => println!("{unit}: idle at {state_label}"),
            StepReport::NotNow => println!("{unit}: not now at {state_label}"),
            StepReport::Done { step, state } => println!("{unit}: {step} done -> {state}"),
            StepReport::Retry {
                step,
                state,
                attempt,
            } => println!("{unit}: {step} retry {attempt} -> {state}"),
            StepReport::Halted { step, state, halt } => {
                println!("{unit}: {step} halted ({halt:?}) -> {state}")
            }
        }
    }
    exit_code
}

fn step_report_json(report: &StepReport) -> Value {
    match report {
        StepReport::Idle => json!({ "status": "idle" }),
        StepReport::NotNow => json!({ "status": "not_now" }),
        StepReport::Done { step, state } => {
            json!({ "status": "done", "step": step, "state": state })
        }
        StepReport::Retry {
            step,
            state,
            attempt,
        } => json!({ "status": "retry", "step": step, "state": state, "attempt": attempt }),
        StepReport::Halted { step, state, halt } => {
            json!({ "status": "halted", "step": step, "state": state, "halt": halt })
        }
    }
}

fn resolve_run_store_dir(
    data: &Path,
    spec_id: &str,
    unit: &str,
    run_dir_opt: Option<&str>,
) -> PathBuf {
    if let Some(dir) = run_dir_opt {
        return PathBuf::from(dir);
    }
    let candidates = [
        data.join("runner").join(spec_id),
        data.join("runner"),
        data.to_path_buf(),
    ];
    for dir in &candidates {
        if matches!(StateStore::new(dir).load(spec_id, unit), Ok(Some(_))) {
            return dir.clone();
        }
    }
    data.join("runner").join(spec_id)
}

struct SpecStepChecks;

impl Checker for SpecStepChecks {
    fn holds(&self, check: &Check, outcome: &Outcome) -> bool {
        if BasicChecks.holds(check, outcome) {
            return true;
        }
        for sep in [": ", "; "] {
            if let Some((head, _)) = check.check.split_once(sep) {
                let prefix = Check {
                    check: head.trim().to_string(),
                    exists: check.exists,
                };
                if BasicChecks.holds(&prefix, outcome) {
                    return true;
                }
            }
        }
        false
    }
}

struct LocalSwitchboardRunner {
    exe: PathBuf,
}

impl StepRunner for LocalSwitchboardRunner {
    fn run(&self, step: &Step, unit: &str) -> Result<Outcome, CoreError> {
        self.run_with_context(step, unit, &StepContext::from_unit(unit))
    }

    fn run_with_context(
        &self,
        step: &Step,
        _unit: &str,
        ctx: &StepContext,
    ) -> Result<Outcome, CoreError> {
        let raw = step.run.command.trim();
        if raw.is_empty() {
            return Ok(Outcome::NotNow);
        }
        if step.run.home != "switchboard" {
            return Ok(Outcome::NotNow);
        }
        let raw_words: Vec<&str> = raw.split_whitespace().collect();
        let words = interpolate_words(&raw_words, ctx)?;
        if !matches!(
            words.first().map(String::as_str),
            Some("switchboard" | "switchboard.exe")
        ) {
            return Ok(Outcome::NotNow);
        }
        let output = Command::new(&self.exe)
            .args(&words[1..])
            .output()
            .map_err(|e| CoreError::Io(format!("spawn {}: {e}", self.exe.display())))?;
        let code = output.status.code().unwrap_or(1);
        if code == i32::from(NOT_NOW_EXIT) {
            return Ok(Outcome::NotNow);
        }
        let parsed_json = serde_json::from_slice::<Value>(&output.stdout).ok();
        Ok(Outcome::Exit {
            code,
            json: parsed_json,
        })
    }
}

fn print_json(value: &Value) {
    if let Ok(text) = serde_json::to_string_pretty(value) {
        println!("{text}");
    }
}

fn usage_err(want_json: bool, message: &str) -> ExitCode {
    if want_json {
        let body = ErrorBody::new(ErrorCode::Usage, message);
        print_json(&json!({ "error": body }));
    }
    eprintln!("{message}");
    ExitCode::from(2)
}

fn core_err(want_json: bool, err: &CoreError) -> ExitCode {
    let body = ErrorBody::from(err);
    if want_json {
        print_json(&json!({ "error": body }));
    }
    eprintln!("{}", body.message);
    ExitCode::from(1)
}
