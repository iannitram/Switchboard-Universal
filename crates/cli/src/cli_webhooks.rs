//! CLI faces for `switchboard webhooks` (`verify`, `apply-dry`, `backfill-plan`)
//! over [`switchboard_core::github::webhooks`], [`switchboard_core::github::webhooks_apply`],
//! and [`switchboard_core::github::webhooks_backfill`].

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use serde_json::{json, Value};
use switchboard_core::clock::UnixSeconds;
use switchboard_core::error::ErrorCode;
use switchboard_core::github::snapshot::RepoSnapshot;
use switchboard_core::github::webhooks::{
    verify_github_signature, BackfillSchedule, WebhookReceiver,
};
use switchboard_core::github::webhooks_apply::apply_webhook_payload;
use switchboard_core::github::webhooks_backfill::{run_backfill_batch, BackfillCursor};
use switchboard_core::rules::Role;
use switchboard_core::unit::lease::TreeEdit;
use switchboard_core::CoreError;

const EXIT_OK: u8 = 0;
const EXIT_FAIL: u8 = 1;
const EXIT_USAGE: u8 = 2;
const DEFAULT_NIGHTLY_HOUR_UTC: u8 = 3;
const DEFAULT_FUNNEL_PATH: &str = "/webhooks/github";
const DEFAULT_EVENT: &str = "push";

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
        &format!("switchboard webhooks: {err}"),
    )
}

fn take_value<'a>(argv: &'a [String], idx: &mut usize, flag: &str) -> Result<&'a str, String> {
    let Some(val) = argv.get(*idx + 1) else {
        return Err(format!("switchboard webhooks: missing value for {flag}"));
    };
    if val.trim().is_empty() || val.starts_with('-') {
        return Err(format!("switchboard webhooks: missing value for {flag}"));
    }
    *idx += 2;
    Ok(val.as_str())
}

fn check_role(json_mode: bool, val: &str) -> Option<ExitCode> {
    if val.trim().is_empty() || Role::parse(val.trim()).is_none() {
        return Some(usage_err(
            json_mode,
            &format!("switchboard webhooks: invalid --role `{val}`"),
        ));
    }
    None
}

fn set_unique<T>(slot: &mut Option<T>, val: T, flag: &str) -> Result<(), String> {
    if slot.replace(val).is_some() {
        return Err(format!("switchboard webhooks: duplicate {flag}"));
    }
    Ok(())
}

fn parse_i64(raw: &str, flag: &str) -> Result<UnixSeconds, String> {
    raw.parse::<UnixSeconds>()
        .map_err(|_| format!("switchboard webhooks: invalid integer `{raw}` for {flag}"))
}

fn parse_nightly_hour(raw: &str) -> Result<u8, String> {
    let hour = raw
        .parse::<u8>()
        .map_err(|_| format!("switchboard webhooks: invalid --nightly-hour `{raw}`"))?;
    if hour >= 24 {
        return Err(format!(
            "switchboard webhooks: --nightly-hour must be 0..=23, got {hour}"
        ));
    }
    Ok(hour)
}

fn load_snapshot(path: &Path) -> Result<RepoSnapshot, CoreError> {
    let raw = fs::read_to_string(path)
        .map_err(|e| CoreError::Io(format!("read {}: {e}", path.display())))?;
    serde_json::from_str(&raw)
        .map_err(|e| CoreError::Parse(format!("parse snapshot {}: {e}", path.display())))
}

fn load_snapshot_vec(path: &Path) -> Result<Vec<RepoSnapshot>, CoreError> {
    let raw = fs::read_to_string(path)
        .map_err(|e| CoreError::Io(format!("read {}: {e}", path.display())))?;
    let val: Value = serde_json::from_str(&raw)
        .map_err(|e| CoreError::Parse(format!("parse {}: {e}", path.display())))?;
    if val.is_array() {
        let vec: Vec<RepoSnapshot> = serde_json::from_value(val).map_err(|e| {
            CoreError::Parse(format!("parse snapshot array {}: {e}", path.display()))
        })?;
        let mut seen = BTreeSet::new();
        for snap in &vec {
            if !seen.insert(snap.repo.trim().to_ascii_lowercase()) {
                return Err(CoreError::Refused(format!(
                    "duplicate repository `{}` in {}",
                    snap.repo,
                    path.display()
                )));
            }
        }
        Ok(vec)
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

fn load_snapshot_map(path: &Path) -> Result<BTreeMap<String, RepoSnapshot>, CoreError> {
    let raw = fs::read_to_string(path)
        .map_err(|e| CoreError::Io(format!("read {}: {e}", path.display())))?;
    let val: Value = serde_json::from_str(&raw)
        .map_err(|e| CoreError::Parse(format!("parse {}: {e}", path.display())))?;
    if val.is_array() {
        let vec: Vec<RepoSnapshot> = serde_json::from_value(val).map_err(|e| {
            CoreError::Parse(format!("parse snapshot array {}: {e}", path.display()))
        })?;
        let mut seen = BTreeSet::new();
        let mut map = BTreeMap::new();
        for snap in vec {
            let repo = snap.repo.clone();
            if !seen.insert(repo.trim().to_ascii_lowercase()) {
                return Err(CoreError::Refused(format!(
                    "duplicate repository `{repo}` in {}",
                    path.display()
                )));
            }
            map.insert(repo, snap);
        }
        Ok(map)
    } else if val.is_object() && val.get("repo").is_none() {
        let raw_map: BTreeMap<String, RepoSnapshot> = serde_json::from_value(val)
            .map_err(|e| CoreError::Parse(format!("parse snapshot map {}: {e}", path.display())))?;
        let mut seen = BTreeSet::new();
        let mut map = BTreeMap::new();
        for (key, snap) in raw_map {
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
            map.insert(snap.repo.clone(), snap);
        }
        Ok(map)
    } else {
        let single: RepoSnapshot = serde_json::from_value(val)
            .map_err(|e| CoreError::Parse(format!("parse snapshot {}: {e}", path.display())))?;
        let mut map = BTreeMap::new();
        map.insert(single.repo.clone(), single);
        Ok(map)
    }
}

/// Entry point dispatched by `main`.
pub fn command(argv: &[String]) -> Option<ExitCode> {
    if argv.is_empty() || wants_help_or_version(argv) {
        return None;
    }
    let mut json_mode = argv.iter().any(|a| a == "--json");
    let start = find_command_index(argv, "webhooks")?;

    let mut i = 0usize;
    while i < start {
        let arg = argv[i].as_str();
        if arg == "--json" {
            json_mode = true;
            i += 1;
        } else if arg == "--role" {
            let Some(val) = argv.get(i + 1).filter(|v| {
                !v.trim().is_empty() && !v.starts_with('-') && v.as_str() != "webhooks"
            }) else {
                return Some(usage_err(
                    json_mode,
                    "switchboard webhooks: missing value for --role",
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
                &format!("switchboard webhooks: unknown prefix flag `{arg}`"),
            ));
        }
    }

    let Some(sub) = argv.get(start + 1).map(String::as_str) else {
        return Some(usage_err(
            json_mode,
            "switchboard webhooks: expected subcommand `verify`, `apply-dry`, or `backfill-plan`",
        ));
    };

    let rest = &argv[start + 2..];
    match sub {
        "verify" => Some(cmd_verify(rest, json_mode)),
        "apply-dry" => Some(cmd_apply_dry(rest, json_mode)),
        "backfill-plan" => Some(cmd_backfill_plan(rest, json_mode)),
        other => Some(usage_err(
            json_mode,
            &format!("switchboard webhooks: unknown subcommand `{other}`"),
        )),
    }
}

fn cmd_verify(rest: &[String], mut json_mode: bool) -> ExitCode {
    let mut secret_file: Option<PathBuf> = None;
    let mut signature: Option<String> = None;
    let mut payload_path: Option<PathBuf> = None;
    let mut funnel_path: Option<String> = None;
    let mut request_path: Option<String> = None;
    let mut event: Option<String> = None;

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
                "--secret-file",
                "--signature",
                "--payload",
                "--funnel-path",
                "--request-path",
                "--event",
            ],
        ) {
            let val = match val {
                Ok(v) => v,
                Err(msg) => return usage_err(json_mode, &msg),
            };
            let res = match flag {
                "--secret-file" => set_unique(&mut secret_file, PathBuf::from(val), flag),
                "--signature" => set_unique(&mut signature, val.to_string(), flag),
                "--payload" => set_unique(&mut payload_path, PathBuf::from(val), flag),
                "--funnel-path" => set_unique(&mut funnel_path, val.to_string(), flag),
                "--request-path" => set_unique(&mut request_path, val.to_string(), flag),
                "--event" => set_unique(&mut event, val.to_string(), flag),
                _ => unreachable!(),
            };
            if let Err(msg) = res {
                return usage_err(json_mode, &msg);
            }
        } else {
            return usage_err(
                json_mode,
                &format!("switchboard webhooks: unexpected argument `{arg}`"),
            );
        }
    }

    let Some(secret_file) = secret_file else {
        return usage_err(json_mode, "switchboard webhooks: --secret-file is required");
    };
    let Some(signature) = signature else {
        return usage_err(json_mode, "switchboard webhooks: --signature is required");
    };
    let Some(payload_path) = payload_path else {
        return usage_err(json_mode, "switchboard webhooks: --payload is required");
    };

    let mut secret = match fs::read(&secret_file) {
        Ok(bytes) => bytes,
        Err(e) => {
            return core_err(
                json_mode,
                CoreError::Io(format!("read {}: {e}", secret_file.display())),
            );
        }
    };
    while matches!(secret.last(), Some(b'\n' | b'\r')) {
        secret.pop();
    }

    let payload = match fs::read(&payload_path) {
        Ok(bytes) => bytes,
        Err(e) => {
            return core_err(
                json_mode,
                CoreError::Io(format!("read {}: {e}", payload_path.display())),
            );
        }
    };

    if let Some(ref fpath) = funnel_path {
        let req_path = request_path.as_deref().unwrap_or(fpath.as_str());
        let ev = event.as_deref().unwrap_or(DEFAULT_EVENT);
        let mut receiver = WebhookReceiver::new(fpath.clone(), secret, None, 16);
        match receiver.receive(req_path, ev, "cli-verify", &signature, &payload) {
            Ok(action) => {
                if json_mode {
                    println!(
                        "{}",
                        json!({
                            "ok": true,
                            "valid": true,
                            "funnel_path": fpath,
                            "request_path": req_path,
                            "event": ev,
                            "action": action,
                        })
                    );
                } else {
                    println!("webhooks verify: ok ({ev} on {req_path})");
                }
                ExitCode::from(EXIT_OK)
            }
            Err(err) => core_err(json_mode, err),
        }
    } else {
        match verify_github_signature(&secret, &payload, &signature) {
            Ok(()) => {
                if json_mode {
                    println!(
                        "{}",
                        json!({
                            "ok": true,
                            "valid": true,
                            "funnel_path": DEFAULT_FUNNEL_PATH,
                            "event": event.as_deref().unwrap_or(DEFAULT_EVENT),
                        })
                    );
                } else {
                    println!("webhooks verify: ok (valid signature)");
                }
                ExitCode::from(EXIT_OK)
            }
            Err(err) => core_err(json_mode, err),
        }
    }
}

fn cmd_apply_dry(rest: &[String], mut json_mode: bool) -> ExitCode {
    let mut snapshot_path: Option<PathBuf> = None;
    let mut event: Option<String> = None;
    let mut payload_path: Option<PathBuf> = None;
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
        } else if let Some((flag, val)) = parse_opt_eq(
            arg,
            rest,
            &mut i,
            &["--snapshot", "--event", "--payload", "--now"],
        ) {
            let val = match val {
                Ok(v) => v,
                Err(msg) => return usage_err(json_mode, &msg),
            };
            let res = match flag {
                "--snapshot" => set_unique(&mut snapshot_path, PathBuf::from(val), flag),
                "--event" => set_unique(&mut event, val.to_string(), flag),
                "--payload" => set_unique(&mut payload_path, PathBuf::from(val), flag),
                "--now" => set_unique(&mut now_raw, val.to_string(), flag),
                _ => unreachable!(),
            };
            if let Err(msg) = res {
                return usage_err(json_mode, &msg);
            }
        } else {
            return usage_err(
                json_mode,
                &format!("switchboard webhooks: unexpected argument `{arg}`"),
            );
        }
    }

    let Some(snapshot_path) = snapshot_path else {
        return usage_err(json_mode, "switchboard webhooks: --snapshot is required");
    };
    let Some(event) = event else {
        return usage_err(json_mode, "switchboard webhooks: --event is required");
    };
    let Some(payload_path) = payload_path else {
        return usage_err(json_mode, "switchboard webhooks: --payload is required");
    };
    let Some(now_raw) = now_raw else {
        return usage_err(json_mode, "switchboard webhooks: --now is required");
    };
    let now = match parse_i64(&now_raw, "--now") {
        Ok(v) => v,
        Err(msg) => return usage_err(json_mode, &msg),
    };

    let mut snapshot = match load_snapshot(&snapshot_path) {
        Ok(s) => s,
        Err(e) => return core_err(json_mode, e),
    };
    let payload_text = match fs::read_to_string(&payload_path) {
        Ok(t) => t,
        Err(e) => {
            return core_err(
                json_mode,
                CoreError::Io(format!("read {}: {e}", payload_path.display())),
            );
        }
    };
    let payload: Value = match serde_json::from_str(&payload_text) {
        Ok(v) => v,
        Err(e) => {
            return core_err(
                json_mode,
                CoreError::Parse(format!("parse payload {}: {e}", payload_path.display())),
            );
        }
    };

    match apply_webhook_payload(&mut snapshot, &event, &payload, now) {
        Ok(outcome) => {
            let tree_edit_path = outcome.tree_edit.as_ref().map(|edit| match edit {
                TreeEdit::CreateExclusive { path, .. }
                | TreeEdit::Upsert { path, .. }
                | TreeEdit::DeleteIfPresent { path, .. } => path.clone(),
            });
            if json_mode {
                println!(
                    "{}",
                    json!({
                        "changed": outcome.changed,
                        "event": outcome.event,
                        "summary": outcome.summary,
                        "tree_edit_path": tree_edit_path,
                        "snapshot": snapshot,
                    })
                );
            } else {
                println!(
                    "webhooks apply-dry: changed={} event={} summary={}",
                    outcome.changed, outcome.event, outcome.summary
                );
            }
            ExitCode::from(EXIT_OK)
        }
        Err(err) => core_err(json_mode, err),
    }
}

fn cmd_backfill_plan(rest: &[String], mut json_mode: bool) -> ExitCode {
    let mut webhooks_path: Option<PathBuf> = None;
    let mut polled_path: Option<PathBuf> = None;
    let mut now_raw: Option<String> = None;
    let mut last_backfill_raw: Option<String> = None;
    let mut nightly_hour_raw: Option<String> = None;
    let mut force = false;

    let mut i = 0usize;
    while i < rest.len() {
        let arg = rest[i].as_str();
        if arg == "--json" {
            json_mode = true;
            i += 1;
        } else if arg == "--force" {
            if force {
                return usage_err(json_mode, "switchboard webhooks: duplicate --force");
            }
            force = true;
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
                "--webhooks",
                "--polled",
                "--now",
                "--last-backfill",
                "--nightly-hour",
            ],
        ) {
            let val = match val {
                Ok(v) => v,
                Err(msg) => return usage_err(json_mode, &msg),
            };
            let res = match flag {
                "--webhooks" => set_unique(&mut webhooks_path, PathBuf::from(val), flag),
                "--polled" => set_unique(&mut polled_path, PathBuf::from(val), flag),
                "--now" => set_unique(&mut now_raw, val.to_string(), flag),
                "--last-backfill" => set_unique(&mut last_backfill_raw, val.to_string(), flag),
                "--nightly-hour" => set_unique(&mut nightly_hour_raw, val.to_string(), flag),
                _ => unreachable!(),
            };
            if let Err(msg) = res {
                return usage_err(json_mode, &msg);
            }
        } else {
            return usage_err(
                json_mode,
                &format!("switchboard webhooks: unexpected argument `{arg}`"),
            );
        }
    }

    let Some(webhooks_path) = webhooks_path else {
        return usage_err(json_mode, "switchboard webhooks: --webhooks is required");
    };
    let Some(polled_path) = polled_path else {
        return usage_err(json_mode, "switchboard webhooks: --polled is required");
    };
    let Some(now_raw) = now_raw else {
        return usage_err(json_mode, "switchboard webhooks: --now is required");
    };
    let now = match parse_i64(&now_raw, "--now") {
        Ok(v) => v,
        Err(msg) => return usage_err(json_mode, &msg),
    };
    let last_backfill_at = match last_backfill_raw {
        Some(ref raw) => match parse_i64(raw, "--last-backfill") {
            Ok(v) => Some(v),
            Err(msg) => return usage_err(json_mode, &msg),
        },
        None => None,
    };
    let nightly_hour_utc = match nightly_hour_raw {
        Some(ref raw) => match parse_nightly_hour(raw) {
            Ok(h) => h,
            Err(msg) => return usage_err(json_mode, &msg),
        },
        None => DEFAULT_NIGHTLY_HOUR_UTC,
    };

    let webhook_snapshots = match load_snapshot_map(&webhooks_path) {
        Ok(m) => m,
        Err(e) => return core_err(json_mode, e),
    };
    let polled_snapshots = match load_snapshot_vec(&polled_path) {
        Ok(v) => v,
        Err(e) => return core_err(json_mode, e),
    };

    let schedule = BackfillSchedule { nightly_hour_utc };
    let cursor = BackfillCursor { last_backfill_at };
    match run_backfill_batch(
        &cursor,
        &webhook_snapshots,
        &polled_snapshots,
        now,
        schedule.nightly_hour_utc,
        force,
    ) {
        Ok(report) => {
            let repos: Vec<Value> = report
                .outcomes
                .iter()
                .map(|o| {
                    json!({
                        "repo": o.repo,
                        "status": o.status,
                        "drift": o.drift,
                        "has_tree_edit": o.tree_edit.is_some(),
                    })
                })
                .collect();
            if json_mode {
                println!(
                    "{}",
                    json!({
                        "ran": report.ran,
                        "next_cursor": report.next_cursor,
                        "tree_edit_count": report.tree_edits.len(),
                        "repos": repos,
                    })
                );
            } else {
                println!(
                    "webhooks backfill-plan: ran={} repos={} tree_edits={}",
                    report.ran,
                    report.outcomes.len(),
                    report.tree_edits.len()
                );
                for o in &report.outcomes {
                    println!(
                        "- {}: {:?} (drift={})",
                        o.repo,
                        o.status,
                        o.drift.has_drift()
                    );
                }
            }
            ExitCode::from(EXIT_OK)
        }
        Err(err) => core_err(json_mode, err),
    }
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
                    return Some((flag, Err(format!("switchboard webhooks: empty {flag}"))));
                }
                return Some((flag, Ok(val)));
            }
        }
    }
    None
}
