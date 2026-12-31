use std::fs;
use std::process::ExitCode;

use serde_json::json;
use switchboard_core::dashboard::{
    check_retirement_gate, evaluate_dashboard_parity, OwnerRetirementApproval, ParityAuditReport,
    RetirementScope, SurfaceStatus,
};
use switchboard_core::error::{ErrorBody, ErrorCode};
use switchboard_core::rules::Role;

const DEFAULT_MAX_AGE_MINUTES: i64 = 60;

/// Handles `switchboard dashboard <parity | retire-check>` commands.
fn wants_help_or_version(argv: &[String]) -> bool {
    argv.first().is_some_and(|a| a == "help")
        || argv
            .iter()
            .any(|a| matches!(a.as_str(), "-h" | "--help" | "-V" | "--version"))
}

fn find_command_index(argv: &[String], target: &str) -> Option<usize> {
    let mut i = 0;
    while i < argv.len() {
        let arg = &argv[i];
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

pub fn command(argv: &[String]) -> Option<ExitCode> {
    if argv.is_empty() || wants_help_or_version(argv) {
        return None;
    }
    let mut json_mode = argv.iter().any(|a| a == "--json");
    let start = find_command_index(argv, "dashboard")?;

    let mut i = 0usize;
    while i < start {
        let arg = argv[i].as_str();
        if arg == "--json" {
            json_mode = true;
            i += 1;
        } else if arg == "--role" {
            let Some(val) = argv.get(i + 1).filter(|v| {
                !v.trim().is_empty() && !v.starts_with('-') && v.as_str() != "dashboard"
            }) else {
                return Some(usage_err(json_mode, "missing value for --role"));
            };
            if Role::parse(val).is_none() {
                return Some(usage_err(
                    json_mode,
                    &format!("invalid --role value: {val}"),
                ));
            }
            i += 2;
        } else if let Some(val) = arg.strip_prefix("--role=") {
            if val.trim().is_empty() || Role::parse(val).is_none() {
                return Some(usage_err(
                    json_mode,
                    &format!("invalid --role value: {val}"),
                ));
            }
            i += 1;
        } else {
            return Some(usage_err(json_mode, &format!("unknown flag: {arg}")));
        }
    }

    let rest = &argv[start + 1..];
    if rest.is_empty() {
        return Some(usage_err(
            json_mode,
            "missing dashboard subcommand (expected parity or retire-check)",
        ));
    }
    let sub = rest[0].as_str();
    let sub_args = &rest[1..];
    if sub_args
        .first()
        .is_some_and(|a| matches!(a.as_str(), "-h" | "--help"))
    {
        return None;
    }

    let code = match sub {
        "parity" => run_parity(sub_args, json_mode),
        "retire-check" => run_retire_check(sub_args, json_mode),
        other => usage_err(
            json_mode,
            &format!("unknown dashboard subcommand: {other} (expected parity or retire-check)"),
        ),
    };
    Some(code)
}

fn run_parity(args: &[String], mut json_mode: bool) -> ExitCode {
    let mut machine: Option<String> = None;
    let mut statuses_path: Option<String> = None;
    let mut max_age: i64 = DEFAULT_MAX_AGE_MINUTES;
    let mut i = 0usize;

    while i < args.len() {
        let arg = args[i].as_str();
        match arg {
            "--json" => {
                json_mode = true;
                i += 1;
            }
            "--machine" => {
                let Some(val) = take_value(args, i, "--machine", json_mode) else {
                    return ExitCode::from(2);
                };
                machine = Some(val);
                i += 2;
            }
            "--statuses" => {
                let Some(val) = take_value(args, i, "--statuses", json_mode) else {
                    return ExitCode::from(2);
                };
                statuses_path = Some(val);
                i += 2;
            }
            "--max-age" => {
                let Some(val) = take_value(args, i, "--max-age", json_mode) else {
                    return ExitCode::from(2);
                };
                match val.parse::<i64>() {
                    Ok(n) if n > 0 => max_age = n,
                    _ => {
                        return usage_err(
                            json_mode,
                            &format!("--max-age must be a positive integer, got: {val}"),
                        );
                    }
                }
                i += 2;
            }
            "--role" => {
                let Some(val) = take_value(args, i, "--role", json_mode) else {
                    return ExitCode::from(2);
                };
                if Role::parse(&val).is_none() {
                    return usage_err(json_mode, &format!("invalid --role value: {val}"));
                }
                i += 2;
            }
            _ if arg.starts_with("--machine=") => {
                let val = &arg["--machine=".len()..];
                if val.is_empty() {
                    return usage_err(json_mode, "--machine= value must not be empty");
                }
                machine = Some(val.to_string());
                i += 1;
            }
            _ if arg.starts_with("--statuses=") => {
                let val = &arg["--statuses=".len()..];
                if val.is_empty() {
                    return usage_err(json_mode, "--statuses= value must not be empty");
                }
                statuses_path = Some(val.to_string());
                i += 1;
            }
            _ if arg.starts_with("--max-age=") => {
                let val = &arg["--max-age=".len()..];
                match val.parse::<i64>() {
                    Ok(n) if n > 0 => max_age = n,
                    _ => {
                        return usage_err(
                            json_mode,
                            &format!("--max-age= must be a positive integer, got: {val}"),
                        );
                    }
                }
                i += 1;
            }
            _ if arg.starts_with("--role=") => {
                let val = &arg["--role=".len()..];
                if val.is_empty() || Role::parse(val).is_none() {
                    return usage_err(json_mode, &format!("invalid --role= value: {val}"));
                }
                i += 1;
            }
            unknown => return usage_err(json_mode, &format!("unknown flag for parity: {unknown}")),
        }
    }

    let Some(machine) = machine else {
        return usage_err(json_mode, "missing required --machine <name>");
    };
    let Some(statuses_path) = statuses_path else {
        return usage_err(json_mode, "missing required --statuses <file>");
    };
    let raw = match fs::read_to_string(&statuses_path) {
        Ok(s) => s,
        Err(e) => return runtime_err(json_mode, &format!("failed to read {statuses_path}: {e}")),
    };
    let statuses: Vec<SurfaceStatus> = match serde_json::from_str(&raw) {
        Ok(v) => v,
        Err(e) => {
            return runtime_err(
                json_mode,
                &format!("failed to parse statuses JSON from {statuses_path}: {e}"),
            );
        }
    };
    let report = match evaluate_dashboard_parity(&machine, max_age, &statuses) {
        Ok(r) => r,
        Err(e) => return runtime_err(json_mode, &e.to_string()),
    };
    if json_mode {
        match serde_json::to_string_pretty(&report) {
            Ok(out) => println!("{out}"),
            Err(e) => return runtime_err(true, &format!("failed to serialize report: {e}")),
        }
    } else {
        println!(
            "parity {}: ready={} max_age={}m missing={} stale={} gaps={}",
            report.machine,
            report.ready,
            report.max_age_minutes,
            report.missing_surfaces.len(),
            report.stale_surfaces.len(),
            report.gaps.len()
        );
    }
    if report.ready {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}

fn run_retire_check(args: &[String], mut json_mode: bool) -> ExitCode {
    let mut reports_path: Option<String> = None;
    let mut approval_path: Option<String> = None;
    let mut machine: Option<String> = None;
    let mut everywhere = false;
    let mut i = 0usize;

    while i < args.len() {
        let arg = args[i].as_str();
        match arg {
            "--json" => {
                json_mode = true;
                i += 1;
            }
            "--everywhere" => {
                everywhere = true;
                i += 1;
            }
            "--reports" => {
                let Some(val) = take_value(args, i, "--reports", json_mode) else {
                    return ExitCode::from(2);
                };
                reports_path = Some(val);
                i += 2;
            }
            "--approval" => {
                let Some(val) = take_value(args, i, "--approval", json_mode) else {
                    return ExitCode::from(2);
                };
                approval_path = Some(val);
                i += 2;
            }
            "--machine" => {
                let Some(val) = take_value(args, i, "--machine", json_mode) else {
                    return ExitCode::from(2);
                };
                machine = Some(val);
                i += 2;
            }
            "--role" => {
                let Some(val) = take_value(args, i, "--role", json_mode) else {
                    return ExitCode::from(2);
                };
                if Role::parse(&val).is_none() {
                    return usage_err(json_mode, &format!("invalid --role value: {val}"));
                }
                i += 2;
            }
            _ if arg.starts_with("--reports=") => {
                let val = &arg["--reports=".len()..];
                if val.is_empty() {
                    return usage_err(json_mode, "--reports= value must not be empty");
                }
                reports_path = Some(val.to_string());
                i += 1;
            }
            _ if arg.starts_with("--approval=") => {
                let val = &arg["--approval=".len()..];
                if val.is_empty() {
                    return usage_err(json_mode, "--approval= value must not be empty");
                }
                approval_path = Some(val.to_string());
                i += 1;
            }
            _ if arg.starts_with("--machine=") => {
                let val = &arg["--machine=".len()..];
                if val.is_empty() {
                    return usage_err(json_mode, "--machine= value must not be empty");
                }
                machine = Some(val.to_string());
                i += 1;
            }
            _ if arg.starts_with("--role=") => {
                let val = &arg["--role=".len()..];
                if val.is_empty() || Role::parse(val).is_none() {
                    return usage_err(json_mode, &format!("invalid --role= value: {val}"));
                }
                i += 1;
            }
            unknown => {
                return usage_err(
                    json_mode,
                    &format!("unknown flag for retire-check: {unknown}"),
                );
            }
        }
    }

    let Some(reports_path) = reports_path else {
        return usage_err(json_mode, "missing required --reports <file>");
    };
    let scope = match (machine, everywhere) {
        (Some(m), false) => RetirementScope::MachineOnly(m),
        (None, true) => RetirementScope::Everywhere,
        (Some(_), true) => {
            return usage_err(json_mode, "cannot specify both --machine and --everywhere");
        }
        (None, false) => {
            return usage_err(
                json_mode,
                "must specify exactly one of --machine <name> or --everywhere",
            );
        }
    };
    let reports_raw = match fs::read_to_string(&reports_path) {
        Ok(s) => s,
        Err(e) => return runtime_err(json_mode, &format!("failed to read {reports_path}: {e}")),
    };
    let reports: Vec<ParityAuditReport> = match serde_json::from_str(&reports_raw) {
        Ok(v) => v,
        Err(e) => {
            return runtime_err(
                json_mode,
                &format!("failed to parse reports JSON from {reports_path}: {e}"),
            );
        }
    };
    let approval: Option<OwnerRetirementApproval> = match approval_path {
        Some(path) => {
            let raw = match fs::read_to_string(&path) {
                Ok(s) => s,
                Err(e) => return runtime_err(json_mode, &format!("failed to read {path}: {e}")),
            };
            match serde_json::from_str(&raw) {
                Ok(a) => Some(a),
                Err(e) => {
                    return runtime_err(
                        json_mode,
                        &format!("failed to parse approval JSON from {path}: {e}"),
                    );
                }
            }
        }
        None => None,
    };

    match check_retirement_gate(&scope, &reports, approval.as_ref()) {
        Ok(()) => {
            if json_mode {
                println!("{}", json!({ "ok": true, "scope": scope }));
            } else {
                println!("retire-check: OK");
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            let msg = e.to_string();
            if json_mode {
                println!("{}", json!({ "ok": false, "error": msg }));
            } else {
                eprintln!("retire-check: refused: {msg}");
            }
            ExitCode::from(1)
        }
    }
}

fn take_value(args: &[String], idx: usize, flag: &str, json_mode: bool) -> Option<String> {
    match args.get(idx + 1) {
        Some(val) if !val.trim().is_empty() && !val.starts_with('-') => Some(val.clone()),
        _ => {
            let _ = usage_err(json_mode, &format!("missing value for {flag}"));
            None
        }
    }
}

fn usage_err(json_mode: bool, msg: &str) -> ExitCode {
    if json_mode {
        let body = ErrorBody::new(ErrorCode::Usage, msg);
        eprintln!(
            "{}",
            serde_json::to_string(&body).unwrap_or_else(|_| format!("{{\"error\":\"{msg}\"}}"))
        );
    } else {
        eprintln!("usage error: {msg}");
    }
    ExitCode::from(2)
}

fn runtime_err(json_mode: bool, msg: &str) -> ExitCode {
    if json_mode {
        println!("{}", json!({ "ok": false, "error": msg }));
    } else {
        eprintln!("error: {msg}");
    }
    ExitCode::from(1)
}
