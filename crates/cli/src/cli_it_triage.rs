//! CLI faces for `switchboard it-triage` (`plan` and `sync-waiting`) over
//! [`switchboard_core::it_dispatch`] and [`switchboard_core::it_waiting`].

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use serde_json::{json, Value};
use switchboard_core::clock::{Clock, SystemClock, UnixSeconds};
use switchboard_core::error::{ErrorBody, ErrorCode};
use switchboard_core::fleet_errors::FleetErrorRecord;
use switchboard_core::github::RepoSnapshot;
use switchboard_core::it_dispatch::{
    dispatch_it_waiting_sync, plan_it_dispatch, ItDispatchPlanInput,
};
use switchboard_core::it_waiting::{TriageCandidateTicket, DEFAULT_MAX_TRIAGE_ATTEMPTS};
use switchboard_core::rules::{self, Role};
use switchboard_core::CoreError;

const EXIT_OK: u8 = 0;
const EXIT_FAIL: u8 = 1;
const EXIT_USAGE: u8 = 2;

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
    let msg = format!("switchboard it-triage: {err}");
    emit_err(json_mode, body.code, EXIT_FAIL, &msg)
}

fn check_role(json_mode: bool, val: &str) -> Option<ExitCode> {
    if val.trim().is_empty() || Role::parse(val.trim()).is_none() {
        let msg = format!("switchboard it-triage: invalid --role `{val}`");
        return Some(usage_err(json_mode, &msg));
    }
    None
}

fn take_val<'a>(argv: &'a [String], idx: &mut usize, flag: &str) -> Result<&'a str, String> {
    let Some(val) = argv.get(*idx + 1) else {
        let msg = format!("switchboard it-triage: missing value for {flag}");
        return Err(msg);
    };
    if val.trim().is_empty() || val.starts_with('-') {
        let msg = format!("switchboard it-triage: missing value for {flag}");
        return Err(msg);
    }
    *idx += 2;
    Ok(val.as_str())
}

fn set_unique<T>(slot: &mut Option<T>, val: T, flag: &str) -> Result<(), String> {
    if slot.replace(val).is_some() {
        let msg = format!("switchboard it-triage: duplicate {flag}");
        return Err(msg);
    }
    Ok(())
}

fn load_snapshots(path: &Path) -> Result<Vec<RepoSnapshot>, CoreError> {
    let disp = path.display();
    let raw = fs::read_to_string(path).map_err(|e| CoreError::Io(format!("read {disp}: {e}")))?;
    let val: Value =
        serde_json::from_str(&raw).map_err(|e| CoreError::Parse(format!("parse {disp}: {e}")))?;
    if val.is_array() {
        serde_json::from_value(val)
            .map_err(|e| CoreError::Parse(format!("parse snapshot array {disp}: {e}")))
    } else if val.is_object() && val.get("repo").is_none() {
        let map: BTreeMap<String, RepoSnapshot> = serde_json::from_value(val)
            .map_err(|e| CoreError::Parse(format!("parse snapshot map {disp}: {e}")))?;
        let mut seen = BTreeSet::new();
        let mut out = Vec::with_capacity(map.len());
        for (key, snap) in map {
            let inner = &snap.repo;
            if !key.trim().eq_ignore_ascii_case(inner.trim()) {
                let msg = format!("snapshot map key `{key}` mismatches `{inner}` in {disp}");
                return Err(CoreError::Refused(msg));
            }
            if !seen.insert(inner.trim().to_ascii_lowercase()) {
                let msg = format!("duplicate repository `{inner}` in {disp}");
                return Err(CoreError::Refused(msg));
            }
            out.push(snap);
        }
        Ok(out)
    } else {
        let single: RepoSnapshot = serde_json::from_value(val)
            .map_err(|e| CoreError::Parse(format!("parse snapshot {disp}: {e}")))?;
        Ok(vec![single])
    }
}

/// Dispatch entry point invoked by `main`.
pub fn command(argv: &[String]) -> Option<ExitCode> {
    if argv.is_empty() || wants_help_or_version(argv) {
        return None;
    }
    let mut json_mode = argv.iter().any(|a| a == "--json");
    let start = find_command_index(argv, "it-triage")?;

    let mut i = 0usize;
    while i < start {
        let arg = argv[i].as_str();
        if arg == "--json" {
            json_mode = true;
            i += 1;
        } else if arg == "--role" {
            let next_val = argv.get(i + 1);
            let next_ok = next_val.filter(|v| {
                !v.trim().is_empty() && !v.starts_with('-') && v.as_str() != "it-triage"
            });
            let Some(val) = next_ok else {
                let msg = "switchboard it-triage: missing value for --role";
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
            let msg = format!("switchboard it-triage: unknown prefix flag `{arg}`");
            return Some(usage_err(json_mode, &msg));
        }
    }

    let Some(sub) = argv.get(start + 1).map(String::as_str) else {
        let msg = "switchboard it-triage: expected subcommand `plan` or `sync-waiting`";
        return Some(usage_err(json_mode, msg));
    };

    let rest = &argv[start + 2..];
    match sub {
        "plan" => Some(cmd_plan(rest, json_mode)),
        "sync-waiting" => Some(cmd_sync_waiting(rest, json_mode)),
        other => {
            let msg = format!("switchboard it-triage: unknown subcommand `{other}`");
            Some(usage_err(json_mode, &msg))
        }
    }
}

fn cmd_plan(rest: &[String], mut json_mode: bool) -> ExitCode {
    let mut errors_path: Option<PathBuf> = None;
    let mut snapshots_path: Option<PathBuf> = None;
    let mut machine: Option<String> = None;
    let mut queued_raw: Option<String> = None;
    let mut no_never_on = false;
    let mut i = 0usize;

    while i < rest.len() {
        let arg = rest[i].as_str();
        if arg == "--json" {
            json_mode = true;
            i += 1;
        } else if arg == "--no-never-on" {
            if no_never_on {
                let msg = "switchboard it-triage: duplicate --no-never-on";
                return usage_err(json_mode, msg);
            }
            no_never_on = true;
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
        } else if arg == "--errors" {
            let val = match take_val(rest, &mut i, "--errors") {
                Ok(v) => v,
                Err(msg) => return usage_err(json_mode, &msg),
            };
            if let Err(msg) = set_unique(&mut errors_path, PathBuf::from(val), "--errors") {
                return usage_err(json_mode, &msg);
            }
        } else if let Some(val) = arg.strip_prefix("--errors=") {
            if val.trim().is_empty() {
                let msg = "switchboard it-triage: empty --errors";
                return usage_err(json_mode, msg);
            }
            if let Err(msg) = set_unique(&mut errors_path, PathBuf::from(val), "--errors") {
                return usage_err(json_mode, &msg);
            }
            i += 1;
        } else if arg == "--snapshots" {
            let val = match take_val(rest, &mut i, "--snapshots") {
                Ok(v) => v,
                Err(msg) => return usage_err(json_mode, &msg),
            };
            if let Err(msg) = set_unique(&mut snapshots_path, PathBuf::from(val), "--snapshots") {
                return usage_err(json_mode, &msg);
            }
        } else if let Some(val) = arg.strip_prefix("--snapshots=") {
            if val.trim().is_empty() {
                let msg = "switchboard it-triage: empty --snapshots";
                return usage_err(json_mode, msg);
            }
            if let Err(msg) = set_unique(&mut snapshots_path, PathBuf::from(val), "--snapshots") {
                return usage_err(json_mode, &msg);
            }
            i += 1;
        } else if arg == "--machine" {
            let val = match take_val(rest, &mut i, "--machine") {
                Ok(v) => v,
                Err(msg) => return usage_err(json_mode, &msg),
            };
            if let Err(msg) = set_unique(&mut machine, val.to_string(), "--machine") {
                return usage_err(json_mode, &msg);
            }
        } else if let Some(val) = arg.strip_prefix("--machine=") {
            if val.trim().is_empty() {
                let msg = "switchboard it-triage: empty --machine";
                return usage_err(json_mode, msg);
            }
            if let Err(msg) = set_unique(&mut machine, val.to_string(), "--machine") {
                return usage_err(json_mode, &msg);
            }
            i += 1;
        } else if arg == "--queued" {
            let val = match take_val(rest, &mut i, "--queued") {
                Ok(v) => v,
                Err(msg) => return usage_err(json_mode, &msg),
            };
            if let Err(msg) = set_unique(&mut queued_raw, val.to_string(), "--queued") {
                return usage_err(json_mode, &msg);
            }
        } else if let Some(val) = arg.strip_prefix("--queued=") {
            if val.trim().is_empty() {
                let msg = "switchboard it-triage: empty --queued";
                return usage_err(json_mode, msg);
            }
            if let Err(msg) = set_unique(&mut queued_raw, val.to_string(), "--queued") {
                return usage_err(json_mode, &msg);
            }
            i += 1;
        } else {
            let msg = format!("switchboard it-triage: unexpected argument `{arg}`");
            return usage_err(json_mode, &msg);
        }
    }

    let (Some(errors_path), Some(snapshots_path), Some(machine)) =
        (errors_path, snapshots_path, machine)
    else {
        let msg = "switchboard it-triage: --errors, --snapshots, and --machine are required";
        return usage_err(json_mode, msg);
    };

    let mut queued = Vec::new();
    if let Some(ref csv) = queued_raw {
        for part in csv.split(',') {
            let tok = part.trim();
            if tok.is_empty() {
                continue;
            }
            let Ok(num) = tok.parse::<u64>() else {
                let msg = format!("switchboard it-triage: invalid issue number `{tok}`");
                return usage_err(json_mode, &msg);
            };
            queued.push(num);
        }
    }

    let err_disp = errors_path.display();
    let err_raw = match fs::read_to_string(&errors_path) {
        Ok(s) => s,
        Err(e) => {
            let err = CoreError::Io(format!("read {err_disp}: {e}"));
            return core_err(json_mode, &err);
        }
    };
    let error_records: Vec<FleetErrorRecord> = match serde_json::from_str(&err_raw) {
        Ok(v) => v,
        Err(e) => {
            let err = CoreError::Parse(format!("parse {err_disp}: {e}"));
            return core_err(json_mode, &err);
        }
    };

    let snapshots = match load_snapshots(&snapshots_path) {
        Ok(s) => s,
        Err(e) => return core_err(json_mode, &e),
    };

    let input = ItDispatchPlanInput {
        error_records: &error_records,
        snapshots: &snapshots,
        origin_machine: &machine,
        already_queued_issues: &queued,
        pipeline_has_never_on: !no_never_on,
    };
    match plan_it_dispatch(&input) {
        Ok(report) => {
            if json_mode {
                match serde_json::to_string(&report) {
                    Ok(line) => println!("{line}"),
                    Err(e) => {
                        let err = CoreError::Parse(e.to_string());
                        return core_err(json_mode, &err);
                    }
                }
            } else {
                let orig = &report.canonical_origin;
                let open_n = report.open_tickets.len();
                let plan_n = report.planned_tickets.len();
                let jobs_n = report.native_triage_jobs.len();
                println!("origin={orig} open={open_n} planned={plan_n} triage_jobs={jobs_n}");
            }
            ExitCode::from(EXIT_OK)
        }
        Err(e) => core_err(json_mode, &e),
    }
}

fn cmd_sync_waiting(rest: &[String], mut json_mode: bool) -> ExitCode {
    let mut data_dir: Option<PathBuf> = None;
    let mut candidates_path: Option<PathBuf> = None;
    let mut machines: Vec<String> = Vec::new();
    let mut max_attempts_raw: Option<String> = None;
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
                let msg = "switchboard it-triage: duplicate --dry-run";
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
        } else if arg == "--data-dir" {
            let val = match take_val(rest, &mut i, "--data-dir") {
                Ok(v) => v,
                Err(msg) => return usage_err(json_mode, &msg),
            };
            if let Err(msg) = set_unique(&mut data_dir, PathBuf::from(val), "--data-dir") {
                return usage_err(json_mode, &msg);
            }
        } else if let Some(val) = arg.strip_prefix("--data-dir=") {
            if val.trim().is_empty() {
                let msg = "switchboard it-triage: empty --data-dir";
                return usage_err(json_mode, msg);
            }
            if let Err(msg) = set_unique(&mut data_dir, PathBuf::from(val), "--data-dir") {
                return usage_err(json_mode, &msg);
            }
            i += 1;
        } else if arg == "--candidates" {
            let val = match take_val(rest, &mut i, "--candidates") {
                Ok(v) => v,
                Err(msg) => return usage_err(json_mode, &msg),
            };
            if let Err(msg) = set_unique(&mut candidates_path, PathBuf::from(val), "--candidates") {
                return usage_err(json_mode, &msg);
            }
        } else if let Some(val) = arg.strip_prefix("--candidates=") {
            if val.trim().is_empty() {
                let msg = "switchboard it-triage: empty --candidates";
                return usage_err(json_mode, msg);
            }
            if let Err(msg) = set_unique(&mut candidates_path, PathBuf::from(val), "--candidates") {
                return usage_err(json_mode, &msg);
            }
            i += 1;
        } else if arg == "--machine" {
            let val = match take_val(rest, &mut i, "--machine") {
                Ok(v) => v,
                Err(msg) => return usage_err(json_mode, &msg),
            };
            machines.push(val.to_string());
        } else if let Some(val) = arg.strip_prefix("--machine=") {
            if val.trim().is_empty() {
                let msg = "switchboard it-triage: empty --machine";
                return usage_err(json_mode, msg);
            }
            machines.push(val.to_string());
            i += 1;
        } else if arg == "--max-attempts" {
            let val = match take_val(rest, &mut i, "--max-attempts") {
                Ok(v) => v,
                Err(msg) => return usage_err(json_mode, &msg),
            };
            if let Err(msg) = set_unique(&mut max_attempts_raw, val.to_string(), "--max-attempts") {
                return usage_err(json_mode, &msg);
            }
        } else if let Some(val) = arg.strip_prefix("--max-attempts=") {
            if val.trim().is_empty() {
                let msg = "switchboard it-triage: empty --max-attempts";
                return usage_err(json_mode, msg);
            }
            if let Err(msg) = set_unique(&mut max_attempts_raw, val.to_string(), "--max-attempts") {
                return usage_err(json_mode, &msg);
            }
            i += 1;
        } else if arg == "--now" {
            let val = match take_val(rest, &mut i, "--now") {
                Ok(v) => v,
                Err(msg) => return usage_err(json_mode, &msg),
            };
            if let Err(msg) = set_unique(&mut now_raw, val.to_string(), "--now") {
                return usage_err(json_mode, &msg);
            }
        } else if let Some(val) = arg.strip_prefix("--now=") {
            if val.trim().is_empty() {
                let msg = "switchboard it-triage: empty --now";
                return usage_err(json_mode, msg);
            }
            if let Err(msg) = set_unique(&mut now_raw, val.to_string(), "--now") {
                return usage_err(json_mode, &msg);
            }
            i += 1;
        } else {
            let msg = format!("switchboard it-triage: unexpected argument `{arg}`");
            return usage_err(json_mode, &msg);
        }
    }

    let (Some(data_dir), Some(candidates_path)) = (data_dir, candidates_path) else {
        let msg = "switchboard it-triage: --data-dir and --candidates are required";
        return usage_err(json_mode, msg);
    };

    if !dry_run {
        let in_worktree = std::env::current_dir()
            .map(|cwd| rules::is_job_worktree(&cwd))
            .unwrap_or(true);
        if in_worktree {
            let msg = "switchboard it-triage: sync-waiting refused in a job worktree";
            return emit_err(json_mode, ErrorCode::InJobWorktree, EXIT_FAIL, msg);
        }
    }

    let max_attempts = match max_attempts_raw {
        Some(ref raw) => match raw.parse::<u32>() {
            Ok(n) if n >= 1 => n,
            _ => {
                let msg = format!("switchboard it-triage: invalid --max-attempts `{raw}`");
                return usage_err(json_mode, &msg);
            }
        },
        None => DEFAULT_MAX_TRIAGE_ATTEMPTS,
    };

    let now = match now_raw {
        Some(ref raw) => match raw.parse::<UnixSeconds>() {
            Ok(n) => n,
            Err(_) => {
                let msg = format!("switchboard it-triage: invalid --now `{raw}`");
                return usage_err(json_mode, &msg);
            }
        },
        None => SystemClock.now(),
    };

    let c_disp = candidates_path.display();
    let c_raw = match fs::read_to_string(&candidates_path) {
        Ok(s) => s,
        Err(e) => {
            let err = CoreError::Io(format!("read {c_disp}: {e}"));
            return core_err(json_mode, &err);
        }
    };
    let candidates: Vec<TriageCandidateTicket> = match serde_json::from_str(&c_raw) {
        Ok(v) => v,
        Err(e) => {
            let err = CoreError::Parse(format!("parse {c_disp}: {e}"));
            return core_err(json_mode, &err);
        }
    };

    match dispatch_it_waiting_sync(
        &data_dir,
        &candidates,
        &machines,
        max_attempts,
        now,
        dry_run,
    ) {
        Ok(outcome) => {
            if json_mode {
                match serde_json::to_string(&outcome) {
                    Ok(line) => println!("{line}"),
                    Err(e) => {
                        let err = CoreError::Parse(e.to_string());
                        return core_err(json_mode, &err);
                    }
                }
            } else {
                let esc = outcome.escalated.len();
                let (add, kept, rem) = (outcome.added, outcome.kept, outcome.removed);
                println!("escalated={esc} added={add} kept={kept} removed={rem}");
            }
            ExitCode::from(EXIT_OK)
        }
        Err(e) => core_err(json_mode, &e),
    }
}
