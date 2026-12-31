//! CLI faces for `switchboard sky-universe` (`bodies`, `orbits`, and `prompt-packet`)
//! over [`switchboard_core::sky::universe`], [`switchboard_core::sky::galaxy`], and
//! [`switchboard_core::sky::prompt_panel`].

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use serde_json::{json, Value};
use switchboard_core::clock::UnixSeconds;
use switchboard_core::error::ErrorCode;
use switchboard_core::github::RepoSnapshot;
use switchboard_core::rules::Role;
use switchboard_core::sky::galaxy::compute_galaxy_orbits;
use switchboard_core::sky::priority;
use switchboard_core::sky::prompt_panel::{
    build_project_prompt_packet, PromptPanelInput, DEFAULT_PROMPT_PANEL_MAX_BYTES,
};
use switchboard_core::sky::universe::classify_universe;
use switchboard_core::CoreError;

const EXIT_OK: u8 = 0;
const EXIT_FAIL: u8 = 1;
const EXIT_USAGE: u8 = 2;
const DEFAULT_TODAY_ISO: &str = "2026-12-31";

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
        if arg.starts_with("--role=") {
            i += 1;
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
        &format!("switchboard sky-universe: {err}"),
    )
}

fn check_role(json_mode: bool, val: &str) -> Option<ExitCode> {
    if val.trim().is_empty() || Role::parse(val.trim()).is_none() {
        return Some(usage_err(
            json_mode,
            &format!("switchboard sky-universe: invalid --role `{val}`"),
        ));
    }
    None
}

fn take_value<'a>(argv: &'a [String], idx: &mut usize, flag: &str) -> Result<&'a str, String> {
    let Some(val) = argv.get(*idx + 1) else {
        return Err(format!(
            "switchboard sky-universe: missing value for {flag}"
        ));
    };
    if val.trim().is_empty() || val.starts_with('-') {
        return Err(format!(
            "switchboard sky-universe: missing value for {flag}"
        ));
    }
    *idx += 2;
    Ok(val.as_str())
}

fn parse_opt_eq<'a>(
    arg: &'a str,
    rest: &'a [String],
    idx: &mut usize,
    flags: &[&'static str],
) -> Option<(&'static str, Result<&'a str, String>)> {
    for &flag in flags {
        if arg == flag {
            return Some((flag, take_value(rest, idx, flag)));
        }
        if let Some(after) = arg.strip_prefix(flag) {
            if let Some(val) = after.strip_prefix('=') {
                *idx += 1;
                if val.trim().is_empty() {
                    return Some((flag, Err(format!("switchboard sky-universe: empty {flag}"))));
                }
                return Some((flag, Ok(val)));
            }
        }
    }
    None
}

fn set_unique<T>(slot: &mut Option<T>, val: T, flag: &str) -> Result<(), String> {
    if slot.replace(val).is_some() {
        return Err(format!("switchboard sky-universe: duplicate {flag}"));
    }
    Ok(())
}

fn load_snapshots(path: &Path) -> Result<Vec<RepoSnapshot>, CoreError> {
    let raw = fs::read_to_string(path)
        .map_err(|e| CoreError::Io(format!("read {}: {e}", path.display())))?;
    let val: Value = serde_json::from_str(&raw)
        .map_err(|e| CoreError::Parse(format!("parse {}: {e}", path.display())))?;
    if val.is_array() {
        serde_json::from_value(val)
            .map_err(|e| CoreError::Parse(format!("parse snapshot array {}: {e}", path.display())))
    } else if val.is_object() && val.get("repo").is_none() {
        let map: BTreeMap<String, RepoSnapshot> = serde_json::from_value(val)
            .map_err(|e| CoreError::Parse(format!("parse snapshot map {}: {e}", path.display())))?;
        let mut seen = BTreeSet::new();
        let mut out = Vec::with_capacity(map.len());
        for (key, snap) in map {
            if !key.trim().eq_ignore_ascii_case(snap.repo.trim()) {
                return Err(CoreError::Refused(format!(
                    "snapshot map key `{key}` mismatches inner repo `{}` in {}",
                    snap.repo,
                    path.display()
                )));
            }
            if !seen.insert(snap.repo.trim().to_ascii_lowercase()) {
                return Err(CoreError::Refused(format!(
                    "duplicate repository `{}` in {}",
                    snap.repo,
                    path.display()
                )));
            }
            out.push(snap);
        }
        Ok(out)
    } else {
        let single: RepoSnapshot = serde_json::from_value(val)
            .map_err(|e| CoreError::Parse(format!("parse snapshot {}: {e}", path.display())))?;
        Ok(vec![single])
    }
}

/// Dispatch entry point invoked by `main`.
pub fn command(argv: &[String]) -> Option<ExitCode> {
    if argv.is_empty() || wants_help_or_version(argv) {
        return None;
    }
    let mut json_mode = argv.iter().any(|a| a == "--json");
    let start = find_command_index(argv, "sky-universe")?;

    let mut i = 0usize;
    while i < start {
        let arg = argv[i].as_str();
        if arg == "--json" {
            json_mode = true;
            i += 1;
        } else if arg == "--role" {
            let Some(val) = argv.get(i + 1).filter(|v| {
                !v.trim().is_empty() && !v.starts_with('-') && v.as_str() != "sky-universe"
            }) else {
                return Some(usage_err(
                    json_mode,
                    "switchboard sky-universe: missing value for --role",
                ));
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
            return Some(usage_err(
                json_mode,
                &format!("switchboard sky-universe: unknown prefix flag `{arg}`"),
            ));
        }
    }

    let Some(sub) = argv.get(start + 1).map(String::as_str) else {
        return Some(usage_err(
            json_mode,
            "switchboard sky-universe: expected subcommand `bodies`, `orbits`, or `prompt-packet`",
        ));
    };

    let rest = &argv[start + 2..];
    match sub {
        "bodies" => Some(cmd_bodies(rest, json_mode)),
        "orbits" => Some(cmd_orbits(rest, json_mode)),
        "prompt-packet" => Some(cmd_prompt_packet(rest, json_mode)),
        other => Some(usage_err(
            json_mode,
            &format!("switchboard sky-universe: unknown subcommand `{other}`"),
        )),
    }
}

fn cmd_bodies(rest: &[String], mut json_mode: bool) -> ExitCode {
    let mut snapshots_path: Option<PathBuf> = None;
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
            if let Some(code) = check_role(json_mode, val) {
                return code;
            }
        } else if let Some(val) = arg.strip_prefix("--role=") {
            if let Some(code) = check_role(json_mode, val) {
                return code;
            }
            i += 1;
        } else if let Some((flag, val)) = parse_opt_eq(arg, rest, &mut i, &["--snapshots"]) {
            let val = match val {
                Ok(v) => v,
                Err(msg) => return usage_err(json_mode, &msg),
            };
            if let Err(msg) = set_unique(&mut snapshots_path, PathBuf::from(val), flag) {
                return usage_err(json_mode, &msg);
            }
        } else {
            return usage_err(
                json_mode,
                &format!("switchboard sky-universe: unexpected argument `{arg}`"),
            );
        }
    }

    let Some(snapshots_path) = snapshots_path else {
        return usage_err(
            json_mode,
            "switchboard sky-universe: --snapshots is required",
        );
    };

    let snapshots = match load_snapshots(&snapshots_path) {
        Ok(s) => s,
        Err(e) => return core_err(json_mode, e),
    };
    match classify_universe(&snapshots) {
        Ok(projects) => {
            if json_mode {
                println!("{}", json!({ "projects": projects }));
            } else {
                for p in &projects {
                    println!(
                        "{}: stage={} body={} brightness={:.2} open={} closed={}",
                        p.repo,
                        p.stage.as_str(),
                        p.body.as_str(),
                        p.brightness,
                        p.open_stars,
                        p.closed_stars
                    );
                }
            }
            ExitCode::from(EXIT_OK)
        }
        Err(e) => core_err(json_mode, e),
    }
}

fn cmd_orbits(rest: &[String], mut json_mode: bool) -> ExitCode {
    let mut priority_path: Option<PathBuf> = None;
    let mut known_path: Option<PathBuf> = None;
    let mut now_raw: Option<String> = None;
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
            if let Some(code) = check_role(json_mode, val) {
                return code;
            }
        } else if let Some(val) = arg.strip_prefix("--role=") {
            if let Some(code) = check_role(json_mode, val) {
                return code;
            }
            i += 1;
        } else if let Some((flag, val)) =
            parse_opt_eq(arg, rest, &mut i, &["--priority", "--known", "--now"])
        {
            let val = match val {
                Ok(v) => v,
                Err(msg) => return usage_err(json_mode, &msg),
            };
            let res = match flag {
                "--priority" => set_unique(&mut priority_path, PathBuf::from(val), flag),
                "--known" => set_unique(&mut known_path, PathBuf::from(val), flag),
                "--now" => set_unique(&mut now_raw, val.to_string(), flag),
                _ => unreachable!(),
            };
            if let Err(msg) = res {
                return usage_err(json_mode, &msg);
            }
        } else {
            return usage_err(
                json_mode,
                &format!("switchboard sky-universe: unexpected argument `{arg}`"),
            );
        }
    }

    let Some(now_raw) = now_raw else {
        return usage_err(json_mode, "switchboard sky-universe: --now is required");
    };
    let Ok(now) = now_raw.parse::<UnixSeconds>() else {
        return usage_err(
            json_mode,
            &format!("switchboard sky-universe: invalid --now `{now_raw}`"),
        );
    };

    let copy = match priority_path {
        Some(path) => {
            let raw = match fs::read_to_string(&path) {
                Ok(t) => t,
                Err(e) => {
                    return core_err(
                        json_mode,
                        CoreError::Io(format!("read {}: {e}", path.display())),
                    );
                }
            };
            match priority::parse(&raw) {
                Ok(c) => Some(c),
                Err(e) => return core_err(json_mode, e),
            }
        }
        None => None,
    };

    let known: Vec<String> = match known_path {
        Some(path) => {
            let raw = match fs::read_to_string(&path) {
                Ok(t) => t,
                Err(e) => {
                    return core_err(
                        json_mode,
                        CoreError::Io(format!("read {}: {e}", path.display())),
                    );
                }
            };
            match serde_json::from_str(&raw) {
                Ok(v) => v,
                Err(e) => {
                    return core_err(
                        json_mode,
                        CoreError::Parse(format!("parse {}: {e}", path.display())),
                    );
                }
            }
        }
        None => Vec::new(),
    };

    match compute_galaxy_orbits(copy.as_ref(), &known, now) {
        Ok(report) => {
            if json_mode {
                match serde_json::to_string(&report) {
                    Ok(line) => println!("{line}"),
                    Err(e) => return core_err(json_mode, CoreError::Parse(e.to_string())),
                }
            } else {
                for orbit in &report.orbits {
                    println!(
                        "{}: ring={:?} distance={:.2} scale={:.2} centre={}",
                        orbit.repo,
                        orbit.ring,
                        orbit.distance_from_centre,
                        orbit.scale,
                        orbit.is_centre
                    );
                }
            }
            ExitCode::from(EXIT_OK)
        }
        Err(e) => core_err(json_mode, e),
    }
}

fn cmd_prompt_packet(rest: &[String], mut json_mode: bool) -> ExitCode {
    let mut snapshot_path: Option<PathBuf> = None;
    let mut ask: Option<String> = None;
    let mut focus_raw: Option<String> = None;
    let mut dist_raw: Option<String> = None;
    let mut rank_raw: Option<String> = None;
    let mut today: Option<String> = None;
    let mut max_bytes_raw: Option<String> = None;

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
            if let Some(code) = check_role(json_mode, val) {
                return code;
            }
        } else if let Some(val) = arg.strip_prefix("--role=") {
            if let Some(code) = check_role(json_mode, val) {
                return code;
            }
            i += 1;
        } else if let Some((flag, val)) = parse_opt_eq(
            arg,
            rest,
            &mut i,
            &[
                "--snapshot",
                "--ask",
                "--focus",
                "--distance",
                "--rank",
                "--today",
                "--max-bytes",
            ],
        ) {
            let val = match val {
                Ok(v) => v,
                Err(msg) => return usage_err(json_mode, &msg),
            };
            let res = match flag {
                "--snapshot" => set_unique(&mut snapshot_path, PathBuf::from(val), flag),
                "--ask" => set_unique(&mut ask, val.to_string(), flag),
                "--focus" => set_unique(&mut focus_raw, val.to_string(), flag),
                "--distance" => set_unique(&mut dist_raw, val.to_string(), flag),
                "--rank" => set_unique(&mut rank_raw, val.to_string(), flag),
                "--today" => set_unique(&mut today, val.to_string(), flag),
                "--max-bytes" => set_unique(&mut max_bytes_raw, val.to_string(), flag),
                _ => unreachable!(),
            };
            if let Err(msg) = res {
                return usage_err(json_mode, &msg);
            }
        } else {
            return usage_err(
                json_mode,
                &format!("switchboard sky-universe: unexpected argument `{arg}`"),
            );
        }
    }

    let Some(snapshot_path) = snapshot_path else {
        return usage_err(
            json_mode,
            "switchboard sky-universe: --snapshot is required",
        );
    };
    let Some(ask) = ask else {
        return usage_err(json_mode, "switchboard sky-universe: --ask is required");
    };

    let focused_issue = match focus_raw {
        Some(ref raw) => match raw.parse::<u64>() {
            Ok(n) => Some(n),
            Err(_) => {
                return usage_err(
                    json_mode,
                    &format!("switchboard sky-universe: invalid --focus `{raw}`"),
                );
            }
        },
        None => None,
    };
    let galaxy_distance = match dist_raw {
        Some(ref raw) => match raw.parse::<f64>() {
            Ok(d) => Some(d),
            Err(_) => {
                return usage_err(
                    json_mode,
                    &format!("switchboard sky-universe: invalid --distance `{raw}`"),
                );
            }
        },
        None => None,
    };
    let priority_rank = match rank_raw {
        Some(ref raw) => match raw.parse::<usize>() {
            Ok(r) => Some(r),
            Err(_) => {
                return usage_err(
                    json_mode,
                    &format!("switchboard sky-universe: invalid --rank `{raw}`"),
                );
            }
        },
        None => None,
    };
    let max_bytes = match max_bytes_raw {
        Some(ref raw) => match raw.parse::<usize>() {
            Ok(m) => m,
            Err(_) => {
                return usage_err(
                    json_mode,
                    &format!("switchboard sky-universe: invalid --max-bytes `{raw}`"),
                );
            }
        },
        None => DEFAULT_PROMPT_PANEL_MAX_BYTES,
    };

    let raw_snap = match fs::read_to_string(&snapshot_path) {
        Ok(t) => t,
        Err(e) => {
            return core_err(
                json_mode,
                CoreError::Io(format!("read {}: {e}", snapshot_path.display())),
            );
        }
    };
    let snapshot: RepoSnapshot = match serde_json::from_str(&raw_snap) {
        Ok(s) => s,
        Err(e) => {
            return core_err(
                json_mode,
                CoreError::Parse(format!("parse {}: {e}", snapshot_path.display())),
            );
        }
    };

    let input = PromptPanelInput {
        snapshot: &snapshot,
        focused_issue,
        galaxy_distance,
        priority_rank,
        today_iso: today.as_deref().unwrap_or(DEFAULT_TODAY_ISO),
        user_ask: &ask,
        max_bytes,
    };
    match build_project_prompt_packet(&input) {
        Ok(packet) => {
            if json_mode {
                match serde_json::to_string(&packet) {
                    Ok(line) => println!("{line}"),
                    Err(e) => return core_err(json_mode, CoreError::Parse(e.to_string())),
                }
            } else {
                print!("{}", packet.prompt);
            }
            ExitCode::from(EXIT_OK)
        }
        Err(e) => core_err(json_mode, e),
    }
}
