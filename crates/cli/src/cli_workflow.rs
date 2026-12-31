//! CLI faces for `switchboard workflow` (`drive-unit` and `drive-bug`) over
//! [`switchboard_core::runner::roadmap_run::drive_unit`] and
//! [`switchboard_core::runner::bug_loop::drive_bug`].

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::Deserialize;
use serde_json::{json, Value};
use switchboard_core::clock::{Clock, FixedClock, SystemClock, UnixSeconds};
use switchboard_core::error::{ErrorBody, ErrorCode};
use switchboard_core::fleet::FleetBridge;
use switchboard_core::rules::{self, Role};
use switchboard_core::runner::bug_loop::{drive_bug, BugEnv, BugOutcome};
use switchboard_core::runner::engine::{BasicChecks, Outcome, StepRunner};
use switchboard_core::runner::roadmap_run::{drive_unit, RunEnv, UnitOutcome};
use switchboard_core::runner::spec::{self, Spec, Step};
use switchboard_core::runner::state::StateStore;
use switchboard_core::runner::waiting::RunnerItems;
use switchboard_core::CoreError;

const EXIT_OK: u8 = 0;
const EXIT_FAIL: u8 = 1;
const EXIT_USAGE: u8 = 2;
const DEFAULT_MAX_STEPS: usize = 32;

static SCRATCH_SEQ: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, Deserialize)]
struct RecordedStepEntry {
    #[serde(default)]
    code: i32,
    #[serde(default)]
    json: Option<Value>,
    #[serde(default)]
    not_now: bool,
}

struct RecordedStepRunner {
    outcomes: BTreeMap<String, RecordedStepEntry>,
}

impl StepRunner for RecordedStepRunner {
    fn run(&self, step: &Step, _unit: &str) -> Result<Outcome, CoreError> {
        if let Some(entry) = self.outcomes.get(&step.id) {
            if entry.not_now || entry.code == 75 {
                return Ok(Outcome::NotNow);
            }
            return Ok(Outcome::Exit {
                code: entry.code,
                json: entry.json.clone(),
            });
        }
        Ok(Outcome::Exit {
            code: 0,
            json: Some(json!({})),
        })
    }
}

fn wants_help_or_version(argv: &[String]) -> bool {
    let is_help = argv.first().is_some_and(|a| a == "help");
    let has_flag = argv
        .iter()
        .any(|a| matches!(a.as_str(), "-h" | "--help" | "-V" | "--version"));
    is_help || has_flag
}

fn find_command_index(argv: &[String], target: &str) -> Option<usize> {
    let mut i = 0usize;
    while i < argv.len() {
        let arg = argv[i].as_str();
        if arg == "--json" {
            i += 1;
            continue;
        }
        if arg == "--role" {
            if i + 1 < argv.len() && argv[i + 1] != target && !argv[i + 1].starts_with('-') {
                i += 2;
            } else {
                i += 1;
            }
            continue;
        }
        if arg.starts_with('-') {
            i += 1;
            continue;
        }
        return (arg == target).then_some(i);
    }
    None
}

fn emit_err(json_mode: bool, code: ErrorCode, exit: u8, msg: &str) -> ExitCode {
    if json_mode {
        let body = ErrorBody::new(code, msg.to_string());
        println!("{}", json!({ "error": body }));
    } else {
        eprintln!("{msg}");
    }
    ExitCode::from(exit)
}

fn usage_err(json_mode: bool, msg: &str) -> ExitCode {
    emit_err(json_mode, ErrorCode::Usage, EXIT_USAGE, msg)
}

fn core_err(json_mode: bool, err: &CoreError) -> ExitCode {
    let body = ErrorBody::from(err);
    let msg = format!("switchboard workflow: {err}");
    emit_err(json_mode, body.code, EXIT_FAIL, &msg)
}

fn check_role(json_mode: bool, val: &str) -> Option<ExitCode> {
    if val.trim().is_empty() || Role::parse(val.trim()).is_none() {
        let msg = format!("switchboard workflow: invalid --role `{val}`");
        return Some(usage_err(json_mode, &msg));
    }
    None
}

fn take_val<'a>(argv: &'a [String], idx: &mut usize, flag: &str) -> Result<&'a str, String> {
    let Some(val) = argv.get(*idx + 1) else {
        let msg = format!("switchboard workflow: missing value for {flag}");
        return Err(msg);
    };
    if val.trim().is_empty() || val.starts_with('-') {
        let msg = format!("switchboard workflow: missing value for {flag}");
        return Err(msg);
    }
    *idx += 2;
    Ok(val.as_str())
}

fn set_unique<T>(slot: &mut Option<T>, val: T, flag: &str) -> Result<(), String> {
    if slot.replace(val).is_some() {
        let msg = format!("switchboard workflow: duplicate {flag}");
        return Err(msg);
    }
    Ok(())
}

fn copy_dir_shallow(src: &Path, dst: &Path) -> Result<(), CoreError> {
    let d_disp = dst.display();
    fs::create_dir_all(dst).map_err(|e| CoreError::Io(format!("mkdir {d_disp}: {e}")))?;
    if !src.is_dir() {
        return Ok(());
    }
    let s_disp = src.display();
    let entries =
        fs::read_dir(src).map_err(|e| CoreError::Io(format!("readdir {s_disp}: {e}")))?;
    for entry in entries {
        let entry = entry.map_err(|e| CoreError::Io(e.to_string()))?;
        let path = entry.path();
        let target = dst.join(entry.file_name());
        if path.is_file() {
            let _ = fs::copy(&path, &target);
        } else if path.is_dir() {
            copy_dir_shallow(&path, &target)?;
        }
    }
    Ok(())
}

fn prepare_scratch(
    state_dir: &Path,
    data_dir: &Path,
) -> Result<(PathBuf, PathBuf, PathBuf), CoreError> {
    let seq = SCRATCH_SEQ.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    let root = std::env::temp_dir().join(format!("sw-workflow-dry-{pid}-{seq}"));
    let _ = fs::remove_dir_all(&root);
    let s_dst = root.join("state");
    let d_dst = root.join("data");
    copy_dir_shallow(state_dir, &s_dst)?;
    copy_dir_shallow(data_dir, &d_dst)?;
    Ok((root, s_dst, d_dst))
}

fn rewrite_pipeline_home_for_recorded(mut spec: Spec) -> Spec {
    for step in &mut spec.steps {
        if step.run.home == "pipeline" {
            step.run.home = "recorded".to_string();
        }
    }
    spec
}

/// Dispatch entry point invoked by `main`.
pub fn command(argv: &[String]) -> Option<ExitCode> {
    if argv.is_empty() || wants_help_or_version(argv) {
        return None;
    }
    let mut json_mode = argv.iter().any(|a| a == "--json");
    let start = find_command_index(argv, "workflow")?;

    let mut i = 0usize;
    while i < start {
        let arg = argv[i].as_str();
        if arg == "--json" {
            json_mode = true;
            i += 1;
        } else if arg == "--role" {
            let next_val = argv.get(i + 1);
            let next_ok = next_val.filter(|v| {
                !v.trim().is_empty() && !v.starts_with('-') && v.as_str() != "workflow"
            });
            let Some(val) = next_ok else {
                let msg = "switchboard workflow: missing value for --role";
                return Some(usage_err(json_mode, msg));
            };
            if let Some(code) = check_role(json_mode, val) {
                return Some(code);
            }
            i += 2;
        } else if let Some(val) = arg.strip_prefix("--role=") {
            if let Some(code) = check_role(json_mode, val) {
                return Some(code);
            }
            i += 1;
        } else {
            let msg = format!("switchboard workflow: unknown prefix flag `{arg}`");
            return Some(usage_err(json_mode, &msg));
        }
    }

    let Some(sub) = argv.get(start + 1).map(String::as_str) else {
        let msg = "switchboard workflow: expected subcommand `drive-unit` or `drive-bug`";
        return Some(usage_err(json_mode, msg));
    };

    let rest = &argv[start + 2..];
    match sub {
        "drive-unit" => Some(cmd_drive(rest, false, json_mode)),
        "drive-bug" => Some(cmd_drive(rest, true, json_mode)),
        other => {
            let msg = format!("switchboard workflow: unknown subcommand `{other}`");
            Some(usage_err(json_mode, &msg))
        }
    }
}

fn cmd_drive(rest: &[String], is_bug: bool, mut json_mode: bool) -> ExitCode {
    let mut spec_path: Option<PathBuf> = None;
    let mut unit: Option<String> = None;
    let mut state_dir: Option<PathBuf> = None;
    let mut data_dir: Option<PathBuf> = None;
    let mut outcomes_path: Option<PathBuf> = None;
    let mut pipeline_dir: Option<PathBuf> = None;
    let mut start_state: Option<String> = None;
    let mut max_steps_raw: Option<String> = None;
    let mut now_raw: Option<String> = None;
    let mut dry_run = false;
    let mut i = 0usize;

    while i < rest.len() {
        let arg = rest[i].as_str();
        if arg == "--json" {
            json_mode = true;
            i += 1;
        } else if arg == "--dry-run" {
            if dry_run {
                let msg = "switchboard workflow: duplicate --dry-run";
                return usage_err(json_mode, msg);
            }
            dry_run = true;
            i += 1;
        } else if arg == "--role" {
            let val = match take_val(rest, &mut i, "--role") {
                Ok(v) => v,
                Err(msg) => return usage_err(json_mode, &msg),
            };
            if let Some(code) = check_role(json_mode, val) {
                return code;
            }
        } else if let Some(val) = arg.strip_prefix("--role=") {
            if let Some(code) = check_role(json_mode, val) {
                return code;
            }
            i += 1;
        } else if arg == "--spec" {
            let val = match take_val(rest, &mut i, "--spec") {
                Ok(v) => v,
                Err(msg) => return usage_err(json_mode, &msg),
            };
            if let Err(msg) = set_unique(&mut spec_path, PathBuf::from(val), "--spec") {
                return usage_err(json_mode, &msg);
            }
        } else if arg == "--unit" {
            let val = match take_val(rest, &mut i, "--unit") {
                Ok(v) => v,
                Err(msg) => return usage_err(json_mode, &msg),
            };
            if let Err(msg) = set_unique(&mut unit, val.to_string(), "--unit") {
                return usage_err(json_mode, &msg);
            }
        } else if arg == "--state-dir" {
            let val = match take_val(rest, &mut i, "--state-dir") {
                Ok(v) => v,
                Err(msg) => return usage_err(json_mode, &msg),
            };
            if let Err(msg) = set_unique(&mut state_dir, PathBuf::from(val), "--state-dir") {
                return usage_err(json_mode, &msg);
            }
        } else if arg == "--data-dir" {
            let val = match take_val(rest, &mut i, "--data-dir") {
                Ok(v) => v,
                Err(msg) => return usage_err(json_mode, &msg),
            };
            if let Err(msg) = set_unique(&mut data_dir, PathBuf::from(val), "--data-dir") {
                return usage_err(json_mode, &msg);
            }
        } else if arg == "--outcomes" {
            let val = match take_val(rest, &mut i, "--outcomes") {
                Ok(v) => v,
                Err(msg) => return usage_err(json_mode, &msg),
            };
            if let Err(msg) = set_unique(&mut outcomes_path, PathBuf::from(val), "--outcomes") {
                return usage_err(json_mode, &msg);
            }
        } else if arg == "--pipeline" {
            let val = match take_val(rest, &mut i, "--pipeline") {
                Ok(v) => v,
                Err(msg) => return usage_err(json_mode, &msg),
            };
            if let Err(msg) = set_unique(&mut pipeline_dir, PathBuf::from(val), "--pipeline") {
                return usage_err(json_mode, &msg);
            }
        } else if arg == "--start-state" && is_bug {
            let val = match take_val(rest, &mut i, "--start-state") {
                Ok(v) => v,
                Err(msg) => return usage_err(json_mode, &msg),
            };
            if let Err(msg) = set_unique(&mut start_state, val.to_string(), "--start-state") {
                return usage_err(json_mode, &msg);
            }
        } else if arg == "--max-steps" {
            let val = match take_val(rest, &mut i, "--max-steps") {
                Ok(v) => v,
                Err(msg) => return usage_err(json_mode, &msg),
            };
            if let Err(msg) = set_unique(&mut max_steps_raw, val.to_string(), "--max-steps") {
                return usage_err(json_mode, &msg);
            }
        } else if arg == "--now" {
            let val = match take_val(rest, &mut i, "--now") {
                Ok(v) => v,
                Err(msg) => return usage_err(json_mode, &msg),
            };
            if let Err(msg) = set_unique(&mut now_raw, val.to_string(), "--now") {
                return usage_err(json_mode, &msg);
            }
        } else {
            let msg = format!("switchboard workflow: unexpected argument `{arg}`");
            return usage_err(json_mode, &msg);
        }
    }

    let (Some(spec_path), Some(unit), Some(state_dir), Some(data_dir)) =
        (spec_path, unit, state_dir, data_dir)
    else {
        let msg =
            "switchboard workflow: --spec, --unit, --state-dir, and --data-dir are required";
        return usage_err(json_mode, msg);
    };

    if !dry_run {
        let in_worktree = std::env::current_dir()
            .map(|cwd| rules::is_job_worktree(&cwd))
            .unwrap_or(true);
        if in_worktree {
            let msg = "switchboard workflow: state mutation refused in a job worktree";
            return emit_err(json_mode, ErrorCode::InJobWorktree, EXIT_FAIL, msg);
        }
    }

    let max_steps = match max_steps_raw {
        Some(ref raw) => match raw.parse::<usize>() {
            Ok(n) if n >= 1 => n,
            _ => {
                let msg = format!("switchboard workflow: invalid --max-steps `{raw}`");
                return usage_err(json_mode, &msg);
            }
        },
        None => DEFAULT_MAX_STEPS,
    };

    let now = match now_raw {
        Some(ref raw) => match raw.parse::<UnixSeconds>() {
            Ok(n) => n,
            Err(_) => {
                let msg = format!("switchboard workflow: invalid --now `{raw}`");
                return usage_err(json_mode, &msg);
            }
        },
        None => SystemClock.now(),
    };

    let loaded_spec = match spec::load(&spec_path) {
        Ok(s) => s,
        Err(e) => return core_err(json_mode, &e),
    };

    let recorded_map: BTreeMap<String, RecordedStepEntry> = match outcomes_path {
        Some(ref p) => {
            let disp = p.display();
            let raw = match fs::read_to_string(p) {
                Ok(s) => s,
                Err(e) => {
                    let err = CoreError::Io(format!("read {disp}: {e}"));
                    return core_err(json_mode, &err);
                }
            };
            match serde_json::from_str(&raw) {
                Ok(m) => m,
                Err(e) => {
                    let err = CoreError::Parse(format!("parse {disp}: {e}"));
                    return core_err(json_mode, &err);
                }
            }
        }
        None => BTreeMap::new(),
    };

    let use_recorded = dry_run || outcomes_path.is_some() || pipeline_dir.is_none();
    let active_spec = if use_recorded {
        rewrite_pipeline_home_for_recorded(loaded_spec)
    } else {
        loaded_spec
    };

    let mut scratch_root: Option<PathBuf> = None;
    let (eff_state_dir, eff_data_dir) = if dry_run {
        match prepare_scratch(&state_dir, &data_dir) {
            Ok((root, s_dir, d_dir)) => {
                scratch_root = Some(root);
                (s_dir, d_dir)
            }
            Err(e) => return core_err(json_mode, &e),
        }
    } else {
        (state_dir, data_dir)
    };

    let pipe_root = pipeline_dir.unwrap_or_else(|| eff_state_dir.clone());
    let bridge = FleetBridge::new(&pipe_root);
    let runner = RecordedStepRunner {
        outcomes: recorded_map,
    };
    let checks = BasicChecks;
    let store = StateStore::new(&eff_state_dir);
    let waiting = RunnerItems::new(&eff_data_dir);
    let clock = FixedClock::at(now);

    let exit_code = if is_bug {
        let env = BugEnv {
            bridge: &bridge,
            runner: &runner,
            checks: &checks,
            store: &store,
            waiting: &waiting,
            clock: &clock,
        };
        match drive_bug(&active_spec, &env, &unit, start_state.as_deref(), max_steps) {
            Ok(outcome) => {
                let (kind, st, steps) = match outcome {
                    BugOutcome::Done { final_state, steps } => ("done", final_state, steps),
                    BugOutcome::WaitingRelease { state, steps } => {
                        ("waiting_release", state, steps)
                    }
                    BugOutcome::WaitingOwner { state, steps } => ("waiting_owner", state, steps),
                    BugOutcome::Stopped { state, steps } => ("stopped", state, steps),
                };
                if json_mode {
                    let payload = json!({
                        "unit": unit,
                        "dry_run": dry_run,
                        "outcome": kind,
                        "state": st,
                        "steps": steps,
                    });
                    println!("{payload}");
                } else {
                    println!("bug unit={unit} outcome={kind} state={st} steps={steps}");
                }
                ExitCode::from(EXIT_OK)
            }
            Err(e) => core_err(json_mode, &e),
        }
    } else {
        let env = RunEnv {
            bridge: &bridge,
            runner: &runner,
            checks: &checks,
            store: &store,
            waiting: &waiting,
            clock: &clock,
        };
        match drive_unit(&active_spec, &env, &unit, max_steps) {
            Ok(outcome) => {
                let (kind, st, steps) = match outcome {
                    UnitOutcome::Done { final_state, steps } => ("done", final_state, steps),
                    UnitOutcome::Waiting { state, steps } => ("waiting", state, steps),
                    UnitOutcome::Parked { state, steps } => ("parked", state, steps),
                    UnitOutcome::Stopped { state, steps } => ("stopped", state, steps),
                };
                if json_mode {
                    let payload = json!({
                        "unit": unit,
                        "dry_run": dry_run,
                        "outcome": kind,
                        "state": st,
                        "steps": steps,
                    });
                    println!("{payload}");
                } else {
                    println!("unit={unit} outcome={kind} state={st} steps={steps}");
                }
                ExitCode::from(EXIT_OK)
            }
            Err(e) => core_err(json_mode, &e),
        }
    };

    if let Some(root) = scratch_root {
        let _ = fs::remove_dir_all(&root);
    }
    exit_code
}
