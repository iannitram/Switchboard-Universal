//! CLI faces for `switchboard caldav list` and `switchboard caldav complete`
//! over [`DirectoryCalDav`] and [`switchboard_core::caldav_sync`].

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::json;
use switchboard_core::caldav::DirectoryCalDav;
use switchboard_core::caldav_sync;
use switchboard_core::clock::UnixSeconds;
use switchboard_core::error::ErrorCode;
use switchboard_core::rules::{is_job_worktree, Role};
use switchboard_core::waiting::Source;
use switchboard_core::CoreError;

const EXIT_OK: u8 = 0;
const EXIT_FAIL: u8 = 1;
const EXIT_USAGE: u8 = 2;

fn wants_help_or_version(argv: &[String]) -> bool {
    argv.first().is_some_and(|a| a == "help")
        || argv
            .iter()
            .any(|a| matches!(a.as_str(), "-h" | "--help" | "-V" | "--version"))
}

fn is_other_global_value_flag(flag: &str) -> bool {
    matches!(
        flag,
        "--project"
            | "--outcome"
            | "--pool"
            | "--plan"
            | "--cap"
            | "--reset"
            | "--cost"
            | "--thread"
            | "--unmet"
    )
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
        if is_other_global_value_flag(arg) {
            i += if i + 1 < argv.len() && !argv[i + 1].starts_with('-') {
                2
            } else {
                1
            };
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
        let payload = json!({
            "error": {
                "code": code.as_str(),
                "message": msg,
                "retryable": code.retryable(),
            }
        });
        eprintln!("{payload}");
    } else {
        eprintln!("{msg}");
    }
    ExitCode::from(exit)
}

fn usage_err(json_mode: bool, msg: &str) -> ExitCode {
    emit_err(json_mode, ErrorCode::Usage, EXIT_USAGE, msg)
}

fn core_err(json_mode: bool, err: CoreError) -> ExitCode {
    let code = match &err {
        CoreError::Refused(_) => ErrorCode::Refused,
        CoreError::Io(_) => ErrorCode::File,
        CoreError::Parse(_) => ErrorCode::Parse,
        CoreError::MissingPath(_) => ErrorCode::SettingMissing,
        CoreError::GitHub(_) => ErrorCode::GitHub,
        CoreError::Fleet(_) => ErrorCode::FleetFailed,
    };
    emit_err(
        json_mode,
        code,
        EXIT_FAIL,
        &format!("switchboard caldav: {err}"),
    )
}

fn take_value<'a>(
    argv: &'a [String],
    idx: &mut usize,
    flag: &str,
    allow_negative_int: bool,
) -> Result<&'a str, String> {
    let Some(val) = argv.get(*idx + 1) else {
        return Err(format!("switchboard caldav: missing value for {flag}"));
    };
    let s = val.as_str();
    let looks_like_flag = if allow_negative_int {
        s.starts_with('-') && s.parse::<i64>().is_err()
    } else {
        s.starts_with('-')
    };
    if s.trim().is_empty() || looks_like_flag {
        return Err(format!("switchboard caldav: missing value for {flag}"));
    }
    *idx += 2;
    Ok(s)
}

fn default_now() -> UnixSeconds {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub fn command(argv: &[String]) -> Option<ExitCode> {
    if argv.is_empty() || wants_help_or_version(argv) {
        return None;
    }
    let mut json_mode = argv.iter().any(|a| a == "--json");
    let start = find_command_index(argv, "caldav")?;

    let mut i = 0usize;
    while i < start {
        let arg = argv[i].as_str();
        if arg == "--json" {
            json_mode = true;
            i += 1;
        } else if arg == "--role" {
            let Some(val) = argv
                .get(i + 1)
                .filter(|v| !v.trim().is_empty() && !v.starts_with('-') && v.as_str() != "caldav")
            else {
                return Some(usage_err(
                    json_mode,
                    "switchboard caldav: missing value for --role",
                ));
            };
            if Role::parse(val).is_none() {
                return Some(usage_err(
                    json_mode,
                    &format!("switchboard caldav: invalid --role `{val}`"),
                ));
            }
            i += 2;
        } else if let Some(val) = arg.strip_prefix("--role=") {
            if val.trim().is_empty() || Role::parse(val).is_none() {
                return Some(usage_err(
                    json_mode,
                    &format!("switchboard caldav: invalid --role `{val}`"),
                ));
            }
            i += 1;
        } else {
            return Some(usage_err(
                json_mode,
                &format!("switchboard caldav: unknown prefix flag `{arg}`"),
            ));
        }
    }

    let Some(sub) = argv.get(start + 1).map(String::as_str) else {
        return Some(usage_err(
            json_mode,
            "switchboard caldav: expected subcommand `list` or `complete`",
        ));
    };

    match sub {
        "list" => Some(run_list(&argv[start + 2..], json_mode)),
        "complete" => Some(run_complete(&argv[start + 2..], json_mode)),
        other => Some(usage_err(
            json_mode,
            &format!("switchboard caldav: unknown subcommand `{other}`"),
        )),
    }
}

fn run_list(rest: &[String], mut json_mode: bool) -> ExitCode {
    let mut caldav_dir: Option<PathBuf> = None;
    let mut data_dir: Option<PathBuf> = None;
    let mut now: Option<UnixSeconds> = None;

    let mut i = 0usize;
    while i < rest.len() {
        let arg = rest[i].as_str();
        if arg == "--json" {
            json_mode = true;
            i += 1;
        } else if arg == "--role" {
            let val = match take_value(rest, &mut i, "--role", false) {
                Ok(v) => v,
                Err(msg) => return usage_err(json_mode, &msg),
            };
            if Role::parse(val).is_none() {
                return usage_err(
                    json_mode,
                    &format!("switchboard caldav: invalid --role `{val}`"),
                );
            }
        } else if let Some(val) = arg.strip_prefix("--role=") {
            if val.trim().is_empty() || Role::parse(val).is_none() {
                return usage_err(
                    json_mode,
                    &format!("switchboard caldav: invalid --role `{val}`"),
                );
            }
            i += 1;
        } else if arg == "--caldav-dir" {
            let val = match take_value(rest, &mut i, "--caldav-dir", false) {
                Ok(v) => v,
                Err(msg) => return usage_err(json_mode, &msg),
            };
            if caldav_dir.replace(PathBuf::from(val)).is_some() {
                return usage_err(json_mode, "switchboard caldav: duplicate --caldav-dir");
            }
        } else if let Some(val) = arg.strip_prefix("--caldav-dir=") {
            if val.trim().is_empty() {
                return usage_err(json_mode, "switchboard caldav: empty --caldav-dir");
            }
            if caldav_dir.replace(PathBuf::from(val)).is_some() {
                return usage_err(json_mode, "switchboard caldav: duplicate --caldav-dir");
            }
            i += 1;
        } else if arg == "--data-dir" {
            let val = match take_value(rest, &mut i, "--data-dir", false) {
                Ok(v) => v,
                Err(msg) => return usage_err(json_mode, &msg),
            };
            if data_dir.replace(PathBuf::from(val)).is_some() {
                return usage_err(json_mode, "switchboard caldav: duplicate --data-dir");
            }
        } else if let Some(val) = arg.strip_prefix("--data-dir=") {
            if val.trim().is_empty() {
                return usage_err(json_mode, "switchboard caldav: empty --data-dir");
            }
            if data_dir.replace(PathBuf::from(val)).is_some() {
                return usage_err(json_mode, "switchboard caldav: duplicate --data-dir");
            }
            i += 1;
        } else if arg == "--now" {
            let val = match take_value(rest, &mut i, "--now", true) {
                Ok(v) => v,
                Err(msg) => return usage_err(json_mode, &msg),
            };
            let Ok(parsed) = val.parse::<i64>() else {
                return usage_err(
                    json_mode,
                    &format!("switchboard caldav: invalid --now `{val}`"),
                );
            };
            if now.replace(parsed).is_some() {
                return usage_err(json_mode, "switchboard caldav: duplicate --now");
            }
        } else if let Some(val) = arg.strip_prefix("--now=") {
            let Ok(parsed) = val.parse::<i64>() else {
                return usage_err(
                    json_mode,
                    &format!("switchboard caldav: invalid --now `{val}`"),
                );
            };
            if now.replace(parsed).is_some() {
                return usage_err(json_mode, "switchboard caldav: duplicate --now");
            }
            i += 1;
        } else {
            return usage_err(
                json_mode,
                &format!("switchboard caldav list: unexpected argument `{arg}`"),
            );
        }
    }

    let Some(caldav_dir) = caldav_dir else {
        return usage_err(
            json_mode,
            "switchboard caldav list: --caldav-dir is required",
        );
    };
    let store = DirectoryCalDav::new(&caldav_dir);
    let ts = now.unwrap_or_else(default_now);

    match caldav_sync::sync_caldav_items(&store, data_dir.as_deref(), ts) {
        Ok(report) => {
            if json_mode {
                let payload = json!({
                    "count": report.items.len(),
                    "newly_seen": report.newly_seen,
                    "carried_seen": report.carried_seen,
                    "dropped_completed": report.dropped_completed,
                    "items": report.items,
                });
                println!("{payload}");
            } else {
                println!("caldav list: {} open tasks", report.items.len());
                for item in &report.items {
                    println!("- {} · {} (since {})", item.link, item.what, item.since);
                }
            }
            ExitCode::from(EXIT_OK)
        }
        Err(err) => core_err(json_mode, err),
    }
}

fn run_complete(rest: &[String], mut json_mode: bool) -> ExitCode {
    let mut caldav_dir: Option<PathBuf> = None;
    let mut data_dir: Option<PathBuf> = None;
    let mut uid: Option<String> = None;
    let mut completed_utc: Option<String> = None;
    let mut now: Option<UnixSeconds> = None;
    let mut force_worktree = false;

    let mut i = 0usize;
    while i < rest.len() {
        let arg = rest[i].as_str();
        if arg == "--json" {
            json_mode = true;
            i += 1;
        } else if arg == "--in-worktree" {
            force_worktree = true;
            i += 1;
        } else if arg == "--role" {
            let val = match take_value(rest, &mut i, "--role", false) {
                Ok(v) => v,
                Err(msg) => return usage_err(json_mode, &msg),
            };
            if Role::parse(val).is_none() {
                return usage_err(
                    json_mode,
                    &format!("switchboard caldav: invalid --role `{val}`"),
                );
            }
        } else if let Some(val) = arg.strip_prefix("--role=") {
            if val.trim().is_empty() || Role::parse(val).is_none() {
                return usage_err(
                    json_mode,
                    &format!("switchboard caldav: invalid --role `{val}`"),
                );
            }
            i += 1;
        } else if arg == "--caldav-dir" {
            let val = match take_value(rest, &mut i, "--caldav-dir", false) {
                Ok(v) => v,
                Err(msg) => return usage_err(json_mode, &msg),
            };
            if caldav_dir.replace(PathBuf::from(val)).is_some() {
                return usage_err(json_mode, "switchboard caldav: duplicate --caldav-dir");
            }
        } else if let Some(val) = arg.strip_prefix("--caldav-dir=") {
            if val.trim().is_empty() {
                return usage_err(json_mode, "switchboard caldav: empty --caldav-dir");
            }
            if caldav_dir.replace(PathBuf::from(val)).is_some() {
                return usage_err(json_mode, "switchboard caldav: duplicate --caldav-dir");
            }
            i += 1;
        } else if arg == "--data-dir" {
            let val = match take_value(rest, &mut i, "--data-dir", false) {
                Ok(v) => v,
                Err(msg) => return usage_err(json_mode, &msg),
            };
            if data_dir.replace(PathBuf::from(val)).is_some() {
                return usage_err(json_mode, "switchboard caldav: duplicate --data-dir");
            }
        } else if let Some(val) = arg.strip_prefix("--data-dir=") {
            if val.trim().is_empty() {
                return usage_err(json_mode, "switchboard caldav: empty --data-dir");
            }
            if data_dir.replace(PathBuf::from(val)).is_some() {
                return usage_err(json_mode, "switchboard caldav: duplicate --data-dir");
            }
            i += 1;
        } else if arg == "--uid" {
            let val = match take_value(rest, &mut i, "--uid", false) {
                Ok(v) => v,
                Err(msg) => return usage_err(json_mode, &msg),
            };
            if uid.replace(val.to_string()).is_some() {
                return usage_err(json_mode, "switchboard caldav: duplicate --uid");
            }
        } else if let Some(val) = arg.strip_prefix("--uid=") {
            if val.trim().is_empty() {
                return usage_err(json_mode, "switchboard caldav: empty --uid");
            }
            if uid.replace(val.to_string()).is_some() {
                return usage_err(json_mode, "switchboard caldav: duplicate --uid");
            }
            i += 1;
        } else if arg == "--completed-utc" {
            let val = match take_value(rest, &mut i, "--completed-utc", false) {
                Ok(v) => v,
                Err(msg) => return usage_err(json_mode, &msg),
            };
            if completed_utc.replace(val.to_string()).is_some() {
                return usage_err(json_mode, "switchboard caldav: duplicate --completed-utc");
            }
        } else if let Some(val) = arg.strip_prefix("--completed-utc=") {
            if val.trim().is_empty() {
                return usage_err(json_mode, "switchboard caldav: empty --completed-utc");
            }
            if completed_utc.replace(val.to_string()).is_some() {
                return usage_err(json_mode, "switchboard caldav: duplicate --completed-utc");
            }
            i += 1;
        } else if arg == "--now" {
            let val = match take_value(rest, &mut i, "--now", true) {
                Ok(v) => v,
                Err(msg) => return usage_err(json_mode, &msg),
            };
            let Ok(parsed) = val.parse::<i64>() else {
                return usage_err(
                    json_mode,
                    &format!("switchboard caldav: invalid --now `{val}`"),
                );
            };
            if now.replace(parsed).is_some() {
                return usage_err(json_mode, "switchboard caldav: duplicate --now");
            }
        } else if let Some(val) = arg.strip_prefix("--now=") {
            let Ok(parsed) = val.parse::<i64>() else {
                return usage_err(
                    json_mode,
                    &format!("switchboard caldav: invalid --now `{val}`"),
                );
            };
            if now.replace(parsed).is_some() {
                return usage_err(json_mode, "switchboard caldav: duplicate --now");
            }
            i += 1;
        } else {
            return usage_err(
                json_mode,
                &format!("switchboard caldav complete: unexpected argument `{arg}`"),
            );
        }
    }

    let in_worktree = force_worktree
        || std::env::current_dir()
            .map(|d| is_job_worktree(&d))
            .unwrap_or(true);
    if in_worktree {
        return emit_err(
            json_mode,
            ErrorCode::InJobWorktree,
            EXIT_FAIL,
            "switchboard caldav complete: refused inside a job worktree",
        );
    }

    let Some(caldav_dir) = caldav_dir else {
        return usage_err(
            json_mode,
            "switchboard caldav complete: --caldav-dir is required",
        );
    };
    let Some(uid) = uid else {
        return usage_err(json_mode, "switchboard caldav complete: --uid is required");
    };

    let mut store = DirectoryCalDav::new(&caldav_dir);
    if let Some(ts_utc) = completed_utc.as_deref() {
        store = store.with_completed_utc(ts_utc);
    }
    let ts = now.unwrap_or_else(default_now);

    match caldav_sync::complete_caldav_waiting_item(&store, data_dir.as_deref(), &uid, ts) {
        Ok(Source::CalDavTask { uid: clean_uid }) => {
            if json_mode {
                let payload = json!({
                    "completed": true,
                    "uid": clean_uid,
                    "link": format!("caldav:{clean_uid}"),
                });
                println!("{payload}");
            } else {
                println!("caldav complete: marked caldav:{clean_uid} done");
            }
            ExitCode::from(EXIT_OK)
        }
        Ok(_) => ExitCode::from(EXIT_OK),
        Err(err) => core_err(json_mode, err),
    }
}
