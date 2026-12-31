//! CLI faces for `switchboard relay` (`ping-check` and `pull-dry`).

use std::fs;
use std::process::ExitCode;

use serde_json::{json, Value};
use switchboard_core::abilities::AbilitiesIndex;
use switchboard_core::clock::UnixSeconds;
use switchboard_core::error::{CoreError, ErrorBody, ErrorCode};
use switchboard_core::relay::{
    handle_wake_and_pull, parse_wake_ping, QueuedRelayJob, RelayDecision, RelayJobRunner,
    RelayJobSource, WakeInbox,
};
use switchboard_core::rules::Role;

struct MemoryJobSource {
    jobs: Vec<QueuedRelayJob>,
}

impl RelayJobSource for MemoryJobSource {
    fn pull_pending_jobs(&self) -> Result<Vec<QueuedRelayJob>, CoreError> {
        Ok(self.jobs.clone())
    }
}

struct DryRunRunner;

impl RelayJobRunner for DryRunRunner {
    fn run_fleet_job(&self, _job: &QueuedRelayJob) -> Result<i32, CoreError> {
        Ok(0)
    }
}

fn usage_error(json_mode: bool, msg: &str) -> ExitCode {
    if json_mode {
        let body = ErrorBody::new(ErrorCode::Usage, msg.to_string());
        if let Ok(line) = serde_json::to_string(&body) {
            eprintln!("{line}");
        } else {
            eprintln!("switchboard relay: {msg}");
        }
    } else {
        eprintln!("switchboard relay: {msg}");
    }
    ExitCode::from(2)
}

fn failure(json_mode: bool, sub: &str, msg: &str) -> ExitCode {
    if json_mode {
        println!("{}", json!({ "ok": false, "error": msg }));
    } else {
        eprintln!("switchboard relay {sub}: {msg}");
    }
    ExitCode::from(1)
}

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

fn validate_prefix_flags(prefix: &[String], json_mode: &mut bool) -> Result<(), String> {
    let mut i = 0;
    while i < prefix.len() {
        let arg = prefix[i].as_str();
        if arg == "--json" {
            *json_mode = true;
            i += 1;
        } else if arg == "--role" {
            let Some(val) = prefix
                .get(i + 1)
                .filter(|v| !v.trim().is_empty() && !v.starts_with('-'))
            else {
                return Err("missing value for --role".to_string());
            };
            if Role::parse(val).is_none() {
                return Err(format!("unknown role '{val}'"));
            }
            i += 2;
        } else if let Some(val) = arg.strip_prefix("--role=") {
            if val.trim().is_empty() || Role::parse(val).is_none() {
                return Err(format!("invalid --role '{val}'"));
            }
            i += 1;
        } else {
            return Err(format!("unknown flag '{arg}'"));
        }
    }
    Ok(())
}

pub fn command(argv: &[String]) -> Option<ExitCode> {
    if argv.is_empty() || wants_help_or_version(argv) {
        return None;
    }

    let mut json_mode = argv.iter().any(|a| a == "--json");
    let cmd_idx = find_command_index(argv, "relay")?;
    if let Err(msg) = validate_prefix_flags(&argv[..cmd_idx], &mut json_mode) {
        return Some(usage_error(json_mode, &msg));
    }

    let after = &argv[cmd_idx + 1..];
    let mut sub_idx = None;
    let mut i = 0;
    while i < after.len() {
        let arg = after[i].as_str();
        if arg == "--json" || arg.starts_with("--role=") {
            i += 1;
        } else if arg == "--role" {
            i += 2;
        } else if arg.starts_with('-') {
            break;
        } else {
            sub_idx = Some(i);
            break;
        }
    }

    let Some(rel_sub) = sub_idx else {
        if let Err(msg) = validate_prefix_flags(after, &mut json_mode) {
            return Some(usage_error(json_mode, &msg));
        }
        return Some(usage_error(
            json_mode,
            "missing subcommand (expected 'ping-check' or 'pull-dry')",
        ));
    };
    if let Err(msg) = validate_prefix_flags(&after[..rel_sub], &mut json_mode) {
        return Some(usage_error(json_mode, &msg));
    }

    let sub = after[rel_sub].as_str();
    let rest = &after[rel_sub + 1..];
    match sub {
        "ping-check" => Some(cmd_ping_check(rest, json_mode)),
        "pull-dry" => Some(cmd_pull_dry(rest, json_mode)),
        other => Some(usage_error(
            json_mode,
            &format!("unknown subcommand '{other}'"),
        )),
    }
}

fn take_val<'a>(
    args: &'a [String],
    i: &mut usize,
    flag: &str,
    json_mode: bool,
) -> Result<&'a str, ExitCode> {
    let Some(val) = args
        .get(*i + 1)
        .filter(|v| !v.trim().is_empty() && !v.starts_with('-'))
    else {
        return Err(usage_error(json_mode, &format!("missing value for {flag}")));
    };
    *i += 2;
    Ok(val.as_str())
}

fn consume_role_flag(args: &[String], i: &mut usize, json_mode: bool) -> Result<bool, ExitCode> {
    let arg = args[*i].as_str();
    if arg == "--role" {
        let val = take_val(args, i, "--role", json_mode)?;
        if Role::parse(val).is_none() {
            return Err(usage_error(json_mode, &format!("unknown role '{val}'")));
        }
        Ok(true)
    } else if let Some(val) = arg.strip_prefix("--role=") {
        if val.trim().is_empty() || Role::parse(val).is_none() {
            return Err(usage_error(json_mode, &format!("invalid --role '{val}'")));
        }
        *i += 1;
        Ok(true)
    } else {
        Ok(false)
    }
}

fn cmd_ping_check(args: &[String], mut json_mode: bool) -> ExitCode {
    let (mut ping_path, mut now, mut max_skew, mut i) = (None, None, None, 0usize);
    while i < args.len() {
        match consume_role_flag(args, &mut i, json_mode) {
            Ok(true) => continue,
            Err(code) => return code,
            Ok(false) => {}
        }
        let arg = args[i].as_str();
        match arg {
            "--json" => {
                json_mode = true;
                i += 1;
            }
            "--now" => {
                let Some(val) = args.get(i + 1) else {
                    return usage_error(json_mode, "missing value for --now");
                };
                match val.parse::<UnixSeconds>() {
                    Ok(s) => now = Some(s),
                    Err(_) => return usage_error(json_mode, "invalid --now"),
                }
                i += 2;
            }
            _ if arg.starts_with("--now=") => {
                match arg["--now=".len()..].parse::<UnixSeconds>() {
                    Ok(s) => now = Some(s),
                    Err(_) => return usage_error(json_mode, "invalid --now"),
                }
                i += 1;
            }
            "--max-skew" => {
                let Some(val) = args.get(i + 1) else {
                    return usage_error(json_mode, "missing value for --max-skew");
                };
                match val.parse::<i64>() {
                    Ok(s) if s >= 0 => max_skew = Some(s),
                    _ => return usage_error(json_mode, "invalid --max-skew"),
                }
                i += 2;
            }
            _ if arg.starts_with("--max-skew=") => {
                match arg["--max-skew=".len()..].parse::<i64>() {
                    Ok(s) if s >= 0 => max_skew = Some(s),
                    _ => return usage_error(json_mode, "invalid --max-skew"),
                }
                i += 1;
            }
            _ if arg.starts_with('-') => {
                return usage_error(json_mode, &format!("unknown flag '{arg}'"))
            }
            _ => {
                if ping_path.is_some() {
                    return usage_error(json_mode, "unexpected positional argument");
                }
                ping_path = Some(arg.to_string());
                i += 1;
            }
        }
    }

    if max_skew.is_some() && now.is_none() {
        return usage_error(json_mode, "--max-skew requires --now");
    }
    let Some(path) = ping_path else {
        return usage_error(json_mode, "missing ping JSON path");
    };
    let raw = match fs::read_to_string(&path) {
        Ok(c) => c,
        Err(e) => {
            return failure(
                json_mode,
                "ping-check",
                &format!("failed to read '{path}': {e}"),
            )
        }
    };
    let ping = match parse_wake_ping(&raw) {
        Ok(p) => p,
        Err(e) => return failure(json_mode, "ping-check", &e.to_string()),
    };
    if let Some(now_secs) = now {
        let mut inbox = WakeInbox::new(max_skew.unwrap_or(300), 64);
        if let Err(e) = inbox.accept(&ping, now_secs) {
            return failure(json_mode, "ping-check", &e.to_string());
        }
    }

    if json_mode {
        println!(
            "{}",
            json!({
                "ok": true,
                "sender": ping.sender,
                "sent_at": ping.sent_at,
                "nonce": ping.nonce
            })
        );
    } else {
        println!(
            "wake ping ok: sender={} sent_at={} nonce={}",
            ping.sender, ping.sent_at, ping.nonce
        );
    }
    ExitCode::SUCCESS
}

fn cmd_pull_dry(args: &[String], mut json_mode: bool) -> ExitCode {
    let (mut machine, mut actions_path, mut jobs_path, mut needs, mut i) =
        (None, None, None, Vec::new(), 0usize);
    while i < args.len() {
        match consume_role_flag(args, &mut i, json_mode) {
            Ok(true) => continue,
            Err(code) => return code,
            Ok(false) => {}
        }
        let arg = args[i].as_str();
        match arg {
            "--json" => {
                json_mode = true;
                i += 1;
            }
            "--machine" => {
                let Ok(v) = take_val(args, &mut i, "--machine", json_mode) else {
                    return ExitCode::from(2);
                };
                machine = Some(v.to_string());
            }
            _ if arg.starts_with("--machine=") => {
                let v = &arg["--machine=".len()..];
                if v.trim().is_empty() {
                    return usage_error(json_mode, "missing value for --machine");
                }
                machine = Some(v.to_string());
                i += 1;
            }
            "--actions" => {
                let Ok(v) = take_val(args, &mut i, "--actions", json_mode) else {
                    return ExitCode::from(2);
                };
                actions_path = Some(v.to_string());
            }
            _ if arg.starts_with("--actions=") => {
                let v = &arg["--actions=".len()..];
                if v.trim().is_empty() {
                    return usage_error(json_mode, "missing value for --actions");
                }
                actions_path = Some(v.to_string());
                i += 1;
            }
            "--jobs" => {
                let Ok(v) = take_val(args, &mut i, "--jobs", json_mode) else {
                    return ExitCode::from(2);
                };
                jobs_path = Some(v.to_string());
            }
            _ if arg.starts_with("--jobs=") => {
                let v = &arg["--jobs=".len()..];
                if v.trim().is_empty() {
                    return usage_error(json_mode, "missing value for --jobs");
                }
                jobs_path = Some(v.to_string());
                i += 1;
            }
            "--need" => {
                let Ok(v) = take_val(args, &mut i, "--need", json_mode) else {
                    return ExitCode::from(2);
                };
                needs.push(v.to_string());
            }
            _ if arg.starts_with("--need=") => {
                let v = &arg["--need=".len()..];
                if v.trim().is_empty() {
                    return usage_error(json_mode, "missing value for --need");
                }
                needs.push(v.to_string());
                i += 1;
            }
            _ if arg.starts_with('-') => {
                return usage_error(json_mode, &format!("unknown flag '{arg}'"))
            }
            _ => {
                return usage_error(
                    json_mode,
                    &format!("unexpected positional argument '{arg}'"),
                )
            }
        }
    }

    let Some(machine) = machine else {
        return usage_error(json_mode, "missing required flag --machine");
    };
    let Some(actions_path) = actions_path else {
        return usage_error(json_mode, "missing required flag --actions");
    };
    let Some(jobs_path) = jobs_path else {
        return usage_error(json_mode, "missing required flag --jobs");
    };

    let actions_raw = match fs::read_to_string(&actions_path) {
        Ok(c) => c,
        Err(e) => {
            return failure(
                json_mode,
                "pull-dry",
                &format!("failed to read '{actions_path}': {e}"),
            )
        }
    };
    let actions_val: Value = match serde_json::from_str(&actions_raw) {
        Ok(v) => v,
        Err(e) => return failure(json_mode, "pull-dry", &format!("invalid actions JSON: {e}")),
    };
    let abilities = match AbilitiesIndex::from_json(&actions_val) {
        Ok(idx) => idx,
        Err(e) => return failure(json_mode, "pull-dry", &e.to_string()),
    };

    let jobs_raw = match fs::read_to_string(&jobs_path) {
        Ok(c) => c,
        Err(e) => {
            return failure(
                json_mode,
                "pull-dry",
                &format!("failed to read '{jobs_path}': {e}"),
            )
        }
    };
    let jobs: Vec<QueuedRelayJob> = match serde_json::from_str(&jobs_raw) {
        Ok(j) => j,
        Err(e) => return failure(json_mode, "pull-dry", &format!("invalid jobs JSON: {e}")),
    };

    let source = MemoryJobSource { jobs };
    let runner = DryRunRunner;
    let decisions: Vec<RelayDecision> =
        match handle_wake_and_pull(&machine, &abilities, &needs, &source, &runner) {
            Ok(list) => list,
            Err(e) => return failure(json_mode, "pull-dry", &e.to_string()),
        };

    if json_mode {
        println!("{}", json!({ "machine": machine, "decisions": decisions }));
    } else {
        for d in &decisions {
            println!("{d:?}");
        }
    }
    ExitCode::SUCCESS
}
