//! CLI faces for `switchboard quests summary` and `switchboard quests badges`
//! over [`switchboard_core::gamification`] and [`switchboard_core::gamification_ledger`].

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use serde_json::{json, Value};
use switchboard_core::error::ErrorCode;
use switchboard_core::gamification::{evaluate_quests, GamificationSummary, StarClosureEvent};
use switchboard_core::gamification_ledger::{project_snapshot_closures, validate_repo_slug};
use switchboard_core::github::snapshot::RepoSnapshot;
use switchboard_core::joblog::JobRow;
use switchboard_core::rules::Role;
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
        &format!("switchboard quests: {err}"),
    )
}

fn take_value<'a>(argv: &'a [String], idx: &mut usize, flag: &str) -> Result<&'a str, String> {
    let Some(val) = argv.get(*idx + 1) else {
        return Err(format!("switchboard quests: missing value for {flag}"));
    };
    if val.trim().is_empty() || val.starts_with('-') {
        return Err(format!("switchboard quests: missing value for {flag}"));
    }
    *idx += 2;
    Ok(val.as_str())
}

fn load_snapshots(path: &Path) -> Result<Vec<RepoSnapshot>, CoreError> {
    let raw = fs::read_to_string(path)
        .map_err(|e| CoreError::Io(format!("read {}: {e}", path.display())))?;
    let val: Value = serde_json::from_str(&raw)
        .map_err(|e| CoreError::Parse(format!("parse {}: {e}", path.display())))?;
    if val.is_array() {
        serde_json::from_value(val)
            .map_err(|e| CoreError::Parse(format!("snapshot array {}: {e}", path.display())))
    } else {
        let single: RepoSnapshot = serde_json::from_value(val)
            .map_err(|e| CoreError::Parse(format!("snapshot {}: {e}", path.display())))?;
        Ok(vec![single])
    }
}

fn load_ledger_rows(path: &Path) -> Result<Vec<JobRow>, CoreError> {
    let raw = fs::read_to_string(path)
        .map_err(|e| CoreError::Io(format!("read {}: {e}", path.display())))?;
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    if trimmed.starts_with('[') {
        return serde_json::from_str(trimmed)
            .map_err(|e| CoreError::Parse(format!("ledger JSON array {}: {e}", path.display())));
    }
    let mut rows = Vec::new();
    for (idx, line) in raw.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let row: JobRow = serde_json::from_str(line).map_err(|e| {
            CoreError::Parse(format!(
                "ledger JSONL {} line {}: {e}",
                path.display(),
                idx + 1
            ))
        })?;
        rows.push(row);
    }
    Ok(rows)
}

pub fn command(argv: &[String]) -> Option<ExitCode> {
    if argv.is_empty() || wants_help_or_version(argv) {
        return None;
    }
    let mut json_mode = argv.iter().any(|a| a == "--json");
    let start = find_command_index(argv, "quests")?;

    let mut i = 0usize;
    while i < start {
        let arg = argv[i].as_str();
        if arg == "--json" {
            json_mode = true;
            i += 1;
        } else if arg == "--role" {
            let Some(val) = argv
                .get(i + 1)
                .filter(|v| !v.trim().is_empty() && !v.starts_with('-') && v.as_str() != "quests")
            else {
                return Some(usage_err(
                    json_mode,
                    "switchboard quests: missing value for --role",
                ));
            };
            if Role::parse(val).is_none() {
                return Some(usage_err(
                    json_mode,
                    &format!("switchboard quests: invalid --role `{val}`"),
                ));
            }
            i += 2;
        } else if let Some(val) = arg.strip_prefix("--role=") {
            if val.trim().is_empty() || Role::parse(val).is_none() {
                return Some(usage_err(
                    json_mode,
                    &format!("switchboard quests: invalid --role `{val}`"),
                ));
            }
            i += 1;
        } else {
            return Some(usage_err(
                json_mode,
                &format!("switchboard quests: unknown prefix flag `{arg}`"),
            ));
        }
    }

    let Some(sub) = argv.get(start + 1).map(String::as_str) else {
        return Some(usage_err(
            json_mode,
            "switchboard quests: expected subcommand `summary` or `badges`",
        ));
    };

    let badges_only = match sub {
        "summary" => false,
        "badges" => true,
        other => {
            return Some(usage_err(
                json_mode,
                &format!("switchboard quests: unknown subcommand `{other}`"),
            ))
        }
    };

    Some(run_quests(&argv[start + 2..], json_mode, badges_only))
}

fn run_quests(rest: &[String], mut json_mode: bool, badges_only: bool) -> ExitCode {
    let mut events_path: Option<PathBuf> = None;
    let mut snapshot_path: Option<PathBuf> = None;
    let mut ledger_path: Option<PathBuf> = None;
    let mut today: Option<String> = None;
    let mut repo_filter: Option<String> = None;

    let mut i = 0usize;
    while i < rest.len() {
        let arg = rest[i].as_str();
        if arg == "--json" {
            json_mode = true;
            i += 1;
        } else if arg == "--role" {
            let val = match take_value(rest, &mut i, "--role") {
                Ok(v) => v,
                Err(msg) => return usage_err(json_mode, &msg),
            };
            if Role::parse(val).is_none() {
                return usage_err(
                    json_mode,
                    &format!("switchboard quests: invalid --role `{val}`"),
                );
            }
        } else if let Some(val) = arg.strip_prefix("--role=") {
            if val.trim().is_empty() || Role::parse(val).is_none() {
                return usage_err(
                    json_mode,
                    &format!("switchboard quests: invalid --role `{val}`"),
                );
            }
            i += 1;
        } else if arg == "--events" {
            let val = match take_value(rest, &mut i, "--events") {
                Ok(v) => v,
                Err(msg) => return usage_err(json_mode, &msg),
            };
            if events_path.replace(PathBuf::from(val)).is_some() {
                return usage_err(json_mode, "switchboard quests: duplicate --events");
            }
        } else if let Some(val) = arg.strip_prefix("--events=") {
            if val.trim().is_empty() {
                return usage_err(json_mode, "switchboard quests: empty --events");
            }
            if events_path.replace(PathBuf::from(val)).is_some() {
                return usage_err(json_mode, "switchboard quests: duplicate --events");
            }
            i += 1;
        } else if arg == "--snapshot" {
            let val = match take_value(rest, &mut i, "--snapshot") {
                Ok(v) => v,
                Err(msg) => return usage_err(json_mode, &msg),
            };
            if snapshot_path.replace(PathBuf::from(val)).is_some() {
                return usage_err(json_mode, "switchboard quests: duplicate --snapshot");
            }
        } else if let Some(val) = arg.strip_prefix("--snapshot=") {
            if val.trim().is_empty() {
                return usage_err(json_mode, "switchboard quests: empty --snapshot");
            }
            if snapshot_path.replace(PathBuf::from(val)).is_some() {
                return usage_err(json_mode, "switchboard quests: duplicate --snapshot");
            }
            i += 1;
        } else if arg == "--ledger" {
            let val = match take_value(rest, &mut i, "--ledger") {
                Ok(v) => v,
                Err(msg) => return usage_err(json_mode, &msg),
            };
            if ledger_path.replace(PathBuf::from(val)).is_some() {
                return usage_err(json_mode, "switchboard quests: duplicate --ledger");
            }
        } else if let Some(val) = arg.strip_prefix("--ledger=") {
            if val.trim().is_empty() {
                return usage_err(json_mode, "switchboard quests: empty --ledger");
            }
            if ledger_path.replace(PathBuf::from(val)).is_some() {
                return usage_err(json_mode, "switchboard quests: duplicate --ledger");
            }
            i += 1;
        } else if arg == "--today" {
            let val = match take_value(rest, &mut i, "--today") {
                Ok(v) => v,
                Err(msg) => return usage_err(json_mode, &msg),
            };
            if today.replace(val.to_string()).is_some() {
                return usage_err(json_mode, "switchboard quests: duplicate --today");
            }
        } else if let Some(val) = arg.strip_prefix("--today=") {
            if val.trim().is_empty() {
                return usage_err(json_mode, "switchboard quests: empty --today");
            }
            if today.replace(val.to_string()).is_some() {
                return usage_err(json_mode, "switchboard quests: duplicate --today");
            }
            i += 1;
        } else if arg == "--repo" {
            let val = match take_value(rest, &mut i, "--repo") {
                Ok(v) => v,
                Err(msg) => return usage_err(json_mode, &msg),
            };
            if repo_filter.replace(val.to_string()).is_some() {
                return usage_err(json_mode, "switchboard quests: duplicate --repo");
            }
        } else if let Some(val) = arg.strip_prefix("--repo=") {
            if val.trim().is_empty() {
                return usage_err(json_mode, "switchboard quests: empty --repo");
            }
            if repo_filter.replace(val.to_string()).is_some() {
                return usage_err(json_mode, "switchboard quests: duplicate --repo");
            }
            i += 1;
        } else {
            return usage_err(
                json_mode,
                &format!("switchboard quests: unexpected argument `{arg}`"),
            );
        }
    }

    if events_path.is_some() == snapshot_path.is_some() {
        return usage_err(
            json_mode,
            "switchboard quests: specify exactly one of --events or --snapshot",
        );
    }
    if ledger_path.is_some() && snapshot_path.is_none() {
        return usage_err(
            json_mode,
            "switchboard quests: --ledger requires --snapshot",
        );
    }
    let Some(today) = today else {
        return usage_err(json_mode, "switchboard quests: --today is required");
    };

    if let Some(ref repo) = repo_filter {
        if let Err(err) = validate_repo_slug(repo) {
            return core_err(json_mode, err);
        }
    }

    let summary_res: Result<GamificationSummary, CoreError> = (|| {
        let mut events: Vec<StarClosureEvent> = if let Some(ref ev_path) = events_path {
            let raw = fs::read_to_string(ev_path)
                .map_err(|e| CoreError::Io(format!("read {}: {e}", ev_path.display())))?;
            serde_json::from_str(&raw)
                .map_err(|e| CoreError::Parse(format!("parse {}: {e}", ev_path.display())))?
        } else if let Some(ref snap_path) = snapshot_path {
            let snaps = load_snapshots(snap_path)?;
            let rows = match ledger_path {
                Some(ref lp) => load_ledger_rows(lp)?,
                None => Vec::new(),
            };
            project_snapshot_closures(&snaps, &rows, &BTreeMap::new())?
        } else {
            Vec::new()
        };

        if let Some(ref target_repo) = repo_filter {
            events.retain(|e| &e.repo == target_repo);
        }
        evaluate_quests(&events, &today)
    })();

    match summary_res {
        Ok(summary) => {
            if badges_only {
                if json_mode {
                    let payload = json!({
                        "level": summary.level,
                        "xp": summary.xp,
                        "badge_count": summary.badges.len(),
                        "badges": summary.badges,
                    });
                    println!("{payload}");
                } else {
                    println!("quests badges: {} earned", summary.badges.len());
                    for badge in &summary.badges {
                        println!("- {}: {} — {}", badge.id, badge.title, badge.reason);
                    }
                }
            } else if json_mode {
                let encoded = serde_json::to_string(&summary).unwrap_or_else(|_| "{}".to_string());
                println!("{encoded}");
            } else {
                println!(
                    "quests summary: level {} ({} xp) · {} stars ({} qwen, {} first-pass) · streak {}d (best {}d) · {} badges",
                    summary.level,
                    summary.xp,
                    summary.total_stars_lit,
                    summary.local_qwen_stars,
                    summary.first_pass_stars,
                    summary.current_streak_days,
                    summary.longest_streak_days,
                    summary.badges.len()
                );
            }
            ExitCode::from(EXIT_OK)
        }
        Err(err) => core_err(json_mode, err),
    }
}
