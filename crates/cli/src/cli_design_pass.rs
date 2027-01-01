//! CLI faces for `switchboard design-pass` (`manifest` and `draft-issue`) over
//! [`switchboard_core::design_pass`].

use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

use serde_json::json;
use switchboard_core::design_pass::{
    audit_scene_directory, prepare_design_pass_draft, DesignPassDraftInput,
};
use switchboard_core::error::{ErrorBody, ErrorCode};
use switchboard_core::rules::Role;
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
    let msg = format!("switchboard design-pass: {err}");
    emit_err(json_mode, body.code, EXIT_FAIL, &msg)
}

fn check_role(json_mode: bool, val: &str) -> Option<ExitCode> {
    if val.trim().is_empty() || Role::parse(val.trim()).is_none() {
        let msg = format!("switchboard design-pass: invalid --role `{val}`");
        return Some(usage_err(json_mode, &msg));
    }
    None
}

fn take_val<'a>(argv: &'a [String], idx: &mut usize, flag: &str) -> Result<&'a str, String> {
    let Some(val) = argv.get(*idx + 1) else {
        let msg = format!("switchboard design-pass: missing value for {flag}");
        return Err(msg);
    };
    if val.trim().is_empty() || val.starts_with('-') {
        let msg = format!("switchboard design-pass: missing value for {flag}");
        return Err(msg);
    }
    *idx += 2;
    Ok(val.as_str())
}

fn set_unique<T>(slot: &mut Option<T>, val: T, flag: &str) -> Result<(), String> {
    if slot.replace(val).is_some() {
        let msg = format!("switchboard design-pass: duplicate {flag}");
        return Err(msg);
    }
    Ok(())
}

/// Dispatch entry point invoked by `main`.
pub fn command(argv: &[String]) -> Option<ExitCode> {
    if argv.is_empty() || wants_help_or_version(argv) {
        return None;
    }
    let mut json_mode = argv.iter().any(|a| a == "--json");
    let start = find_command_index(argv, "design-pass")?;

    let mut i = 0usize;
    while i < start {
        let arg = argv[i].as_str();
        if arg == "--json" {
            json_mode = true;
            i += 1;
        } else if arg == "--role" {
            let next_val = argv.get(i + 1);
            let next_ok = next_val.filter(|v| {
                !v.trim().is_empty() && !v.starts_with('-') && v.as_str() != "design-pass"
            });
            let Some(val) = next_ok else {
                let msg = "switchboard design-pass: missing value for --role";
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
            let msg = format!("switchboard design-pass: unknown prefix flag `{arg}`");
            return Some(usage_err(json_mode, &msg));
        }
    }

    let Some(sub) = argv.get(start + 1).map(String::as_str) else {
        let msg = "switchboard design-pass: expected subcommand `manifest` or `draft-issue`";
        return Some(usage_err(json_mode, msg));
    };

    let rest = &argv[start + 2..];
    match sub {
        "manifest" => Some(cmd_manifest(rest, json_mode)),
        "draft-issue" => Some(cmd_draft_issue(rest, json_mode)),
        other => {
            let msg = format!("switchboard design-pass: unknown subcommand `{other}`");
            Some(usage_err(json_mode, &msg))
        }
    }
}

fn cmd_manifest(rest: &[String], mut json_mode: bool) -> ExitCode {
    let mut scenes_dir: Option<PathBuf> = None;
    let mut i = 0usize;

    while i < rest.len() {
        let arg = rest[i].as_str();
        if arg == "--json" {
            json_mode = true;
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
        } else if arg == "--scenes-dir" {
            let val = match take_val(rest, &mut i, "--scenes-dir") {
                Ok(v) => v,
                Err(msg) => return usage_err(json_mode, &msg),
            };
            if let Err(msg) = set_unique(&mut scenes_dir, PathBuf::from(val), "--scenes-dir") {
                return usage_err(json_mode, &msg);
            }
        } else if let Some(val) = arg.strip_prefix("--scenes-dir=") {
            if val.trim().is_empty() {
                let msg = "switchboard design-pass: empty --scenes-dir";
                return usage_err(json_mode, msg);
            }
            if let Err(msg) = set_unique(&mut scenes_dir, PathBuf::from(val), "--scenes-dir") {
                return usage_err(json_mode, &msg);
            }
            i += 1;
        } else {
            let msg = format!("switchboard design-pass: unexpected argument `{arg}`");
            return usage_err(json_mode, &msg);
        }
    }

    let Some(scenes_dir) = scenes_dir else {
        let msg = "switchboard design-pass: --scenes-dir is required";
        return usage_err(json_mode, msg);
    };

    match audit_scene_directory(&scenes_dir) {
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
                let cov = report.all_views_covered;
                let rdy = report.ready_for_owner_review;
                let miss = report.missing_views.len();
                let inv = report.invalid_png_files.len();
                println!("all_covered={cov} ready={rdy} missing={miss} invalid={inv}");
            }
            ExitCode::from(EXIT_OK)
        }
        Err(e) => core_err(json_mode, &e),
    }
}

fn cmd_draft_issue(rest: &[String], mut json_mode: bool) -> ExitCode {
    let mut input_path: Option<PathBuf> = None;
    let mut scenes_dir: Option<PathBuf> = None;
    let mut i = 0usize;

    while i < rest.len() {
        let arg = rest[i].as_str();
        if arg == "--json" {
            json_mode = true;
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
        } else if arg == "--input" {
            let val = match take_val(rest, &mut i, "--input") {
                Ok(v) => v,
                Err(msg) => return usage_err(json_mode, &msg),
            };
            if let Err(msg) = set_unique(&mut input_path, PathBuf::from(val), "--input") {
                return usage_err(json_mode, &msg);
            }
        } else if let Some(val) = arg.strip_prefix("--input=") {
            if val.trim().is_empty() {
                let msg = "switchboard design-pass: empty --input";
                return usage_err(json_mode, msg);
            }
            if let Err(msg) = set_unique(&mut input_path, PathBuf::from(val), "--input") {
                return usage_err(json_mode, &msg);
            }
            i += 1;
        } else if arg == "--scenes-dir" {
            let val = match take_val(rest, &mut i, "--scenes-dir") {
                Ok(v) => v,
                Err(msg) => return usage_err(json_mode, &msg),
            };
            if let Err(msg) = set_unique(&mut scenes_dir, PathBuf::from(val), "--scenes-dir") {
                return usage_err(json_mode, &msg);
            }
        } else if let Some(val) = arg.strip_prefix("--scenes-dir=") {
            if val.trim().is_empty() {
                let msg = "switchboard design-pass: empty --scenes-dir";
                return usage_err(json_mode, msg);
            }
            if let Err(msg) = set_unique(&mut scenes_dir, PathBuf::from(val), "--scenes-dir") {
                return usage_err(json_mode, &msg);
            }
            i += 1;
        } else {
            let msg = format!("switchboard design-pass: unexpected argument `{arg}`");
            return usage_err(json_mode, &msg);
        }
    }

    let Some(input_path) = input_path else {
        let msg = "switchboard design-pass: --input is required";
        return usage_err(json_mode, msg);
    };

    let disp = input_path.display();
    let raw = match fs::read_to_string(&input_path) {
        Ok(s) => s,
        Err(e) => {
            let err = CoreError::Io(format!("read {disp}: {e}"));
            return core_err(json_mode, &err);
        }
    };
    let draft_input: DesignPassDraftInput = match serde_json::from_str(&raw) {
        Ok(d) => d,
        Err(e) => {
            let err = CoreError::Parse(format!("parse {disp}: {e}"));
            return core_err(json_mode, &err);
        }
    };

    match prepare_design_pass_draft(&draft_input, scenes_dir.as_deref()) {
        Ok(validated) => {
            if json_mode {
                match serde_json::to_string(&validated) {
                    Ok(line) => println!("{line}"),
                    Err(e) => {
                        let err = CoreError::Parse(e.to_string());
                        return core_err(json_mode, &err);
                    }
                }
            } else {
                let title = &validated.title;
                let lbls = validated.labels.join(",");
                let rdy = validated.ready_to_file;
                println!("title={title} labels={lbls} ready_to_file={rdy}");
            }
            ExitCode::from(EXIT_OK)
        }
        Err(e) => core_err(json_mode, &e),
    }
}
