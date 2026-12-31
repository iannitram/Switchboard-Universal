//! CLI faces for `switchboard fleet-native` (`budget`, `allow`, `pick`, `classify`, `ghq-enqueue`, `ghq-claim`, `card-record`, `actions`, `window`, `status`, and `run-lane`).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::process::ExitCode;

use serde_json::{json, Value};
use switchboard_core::abilities::AbilitiesIndex;
use switchboard_core::clock::UnixSeconds;
use switchboard_core::error::{ErrorBody, ErrorCode};
use switchboard_core::fleet_native::actions::{
    load_native_actions_from_root, parse_live_context_windows, KNOWN_SERVICES,
};
use switchboard_core::fleet_native::budget::{
    allow_spend, evaluate_fleet_budget, NativePoolBudget, PoolReadingInput, PoolWindowConfig,
};
use switchboard_core::fleet_native::ghq::{GhqKind, GhqStore};
use switchboard_core::fleet_native::ledger::{NativeDoneCard, NativeLedgerStore};
use switchboard_core::fleet_native::pick::{
    classify_done_card, pick_next_job, NativeJobCandidate, PickDecision,
};
use switchboard_core::fleet_native::run_lane::{
    resolve_picked_lane_run, PickedLaneDecision, PickedLaneLock, PickedLaneRunRequest,
};
use switchboard_core::fleet_native::status::{inspect_fleet_status, DEFAULT_STALE_RUN_SECS};
use switchboard_core::loadouts::MachineLoadout;
use switchboard_core::rules::Role;

fn usage_error(json_mode: bool, msg: &str) -> ExitCode {
    if json_mode {
        let body = ErrorBody::new(ErrorCode::Usage, msg.to_string());
        if let Ok(line) = serde_json::to_string(&body) {
            eprintln!("{line}");
        } else {
            eprintln!("switchboard fleet-native: {msg}");
        }
    } else {
        eprintln!("switchboard fleet-native: {msg}");
    }
    ExitCode::from(2)
}

fn failure(json_mode: bool, sub: &str, msg: &str) -> ExitCode {
    if json_mode {
        println!("{}", json!({ "ok": false, "error": msg }));
    } else {
        eprintln!("switchboard fleet-native {sub}: {msg}");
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

fn load_budget_inputs(
    config_path: &str,
    readings_path: &str,
    now: UnixSeconds,
) -> Result<BTreeMap<String, NativePoolBudget>, String> {
    let cfg_raw = fs::read_to_string(config_path)
        .map_err(|e| format!("failed to read '{config_path}': {e}"))?;
    let configs: Vec<PoolWindowConfig> =
        serde_json::from_str(&cfg_raw).map_err(|e| format!("invalid pools JSON: {e}"))?;
    let r_raw = fs::read_to_string(readings_path)
        .map_err(|e| format!("failed to read '{readings_path}': {e}"))?;
    let readings: BTreeMap<String, PoolReadingInput> =
        serde_json::from_str(&r_raw).map_err(|e| format!("invalid readings JSON: {e}"))?;
    evaluate_fleet_budget(&configs, &readings, now).map_err(|e| e.to_string())
}

/// Dispatch handler for `switchboard fleet-native`.
pub fn command(argv: &[String]) -> Option<ExitCode> {
    if argv.is_empty() || wants_help_or_version(argv) {
        return None;
    }

    let mut json_mode = argv.iter().any(|a| a == "--json");
    let cmd_idx = find_command_index(argv, "fleet-native")?;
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
            "missing subcommand (expected 'budget', 'allow', 'pick', 'classify', 'ghq-enqueue', 'ghq-claim', 'card-record', 'actions', 'window', 'status', or 'run-lane')",
        ));
    };
    if let Err(msg) = validate_prefix_flags(&after[..rel_sub], &mut json_mode) {
        return Some(usage_error(json_mode, &msg));
    }

    let sub = after[rel_sub].as_str();
    let rest = &after[rel_sub + 1..];
    match sub {
        "budget" => Some(cmd_budget(rest, json_mode)),
        "allow" => Some(cmd_allow(rest, json_mode)),
        "pick" => Some(cmd_pick(rest, json_mode)),
        "classify" => Some(cmd_classify(rest, json_mode)),
        "ghq-enqueue" => Some(cmd_ghq_enqueue(rest, json_mode)),
        "ghq-claim" => Some(cmd_ghq_claim(rest, json_mode)),
        "card-record" => Some(cmd_card_record(rest, json_mode)),
        "actions" => Some(cmd_actions(rest, json_mode)),
        "window" => Some(cmd_window(rest, json_mode)),
        "status" => Some(cmd_status(rest, json_mode)),
        "run-lane" => Some(cmd_run_lane(rest, json_mode)),
        other => Some(usage_error(
            json_mode,
            &format!("unknown subcommand '{other}'"),
        )),
    }
}

fn cmd_budget(args: &[String], mut json_mode: bool) -> ExitCode {
    let (mut config_path, mut readings_path, mut now, mut i) = (None, None, None, 0usize);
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
            "--config" => {
                let Ok(v) = take_val(args, &mut i, "--config", json_mode) else {
                    return ExitCode::from(2);
                };
                config_path = Some(v.to_string());
            }
            _ if arg.starts_with("--config=") => {
                let v = &arg["--config=".len()..];
                if v.trim().is_empty() {
                    return usage_error(json_mode, "missing value for --config");
                }
                config_path = Some(v.to_string());
                i += 1;
            }
            "--readings" => {
                let Ok(v) = take_val(args, &mut i, "--readings", json_mode) else {
                    return ExitCode::from(2);
                };
                readings_path = Some(v.to_string());
            }
            _ if arg.starts_with("--readings=") => {
                let v = &arg["--readings=".len()..];
                if v.trim().is_empty() {
                    return usage_error(json_mode, "missing value for --readings");
                }
                readings_path = Some(v.to_string());
                i += 1;
            }
            "--now" => {
                let Some(v) = args.get(i + 1) else {
                    return usage_error(json_mode, "missing value for --now");
                };
                match v.parse::<UnixSeconds>() {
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
    let Some(cfg) = config_path else {
        return usage_error(json_mode, "missing required flag --config");
    };
    let Some(rd) = readings_path else {
        return usage_error(json_mode, "missing required flag --readings");
    };
    let Some(now) = now else {
        return usage_error(json_mode, "missing required flag --now");
    };

    let budgets = match load_budget_inputs(&cfg, &rd, now) {
        Ok(m) => m,
        Err(msg) => return failure(json_mode, "budget", &msg),
    };
    if json_mode {
        match serde_json::to_string(&budgets) {
            Ok(line) => println!("{line}"),
            Err(e) => return failure(json_mode, "budget", &e.to_string()),
        }
    } else {
        for (pool, b) in &budgets {
            println!(
                "{pool}: verdict={} pct={:.1} expected={:.1} delta={:.1} room={:.1} stale={}",
                b.verdict, b.pct, b.expected, b.delta, b.room_points, b.stale
            );
        }
    }
    ExitCode::SUCCESS
}

fn cmd_allow(args: &[String], mut json_mode: bool) -> ExitCode {
    let (mut config_path, mut readings_path, mut pool, mut now, mut i) =
        (None, None, None, None, 0usize);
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
            "--config" => {
                let Ok(v) = take_val(args, &mut i, "--config", json_mode) else {
                    return ExitCode::from(2);
                };
                config_path = Some(v.to_string());
            }
            _ if arg.starts_with("--config=") => {
                let v = &arg["--config=".len()..];
                if v.trim().is_empty() {
                    return usage_error(json_mode, "missing value for --config");
                }
                config_path = Some(v.to_string());
                i += 1;
            }
            "--readings" => {
                let Ok(v) = take_val(args, &mut i, "--readings", json_mode) else {
                    return ExitCode::from(2);
                };
                readings_path = Some(v.to_string());
            }
            _ if arg.starts_with("--readings=") => {
                let v = &arg["--readings=".len()..];
                if v.trim().is_empty() {
                    return usage_error(json_mode, "missing value for --readings");
                }
                readings_path = Some(v.to_string());
                i += 1;
            }
            "--pool" => {
                let Ok(v) = take_val(args, &mut i, "--pool", json_mode) else {
                    return ExitCode::from(2);
                };
                pool = Some(v.to_string());
            }
            _ if arg.starts_with("--pool=") => {
                let v = &arg["--pool=".len()..];
                if v.trim().is_empty() {
                    return usage_error(json_mode, "missing value for --pool");
                }
                pool = Some(v.to_string());
                i += 1;
            }
            "--now" => {
                let Some(v) = args.get(i + 1) else {
                    return usage_error(json_mode, "missing value for --now");
                };
                match v.parse::<UnixSeconds>() {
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
    let Some(cfg) = config_path else {
        return usage_error(json_mode, "missing required flag --config");
    };
    let Some(rd) = readings_path else {
        return usage_error(json_mode, "missing required flag --readings");
    };
    let Some(pool) = pool else {
        return usage_error(json_mode, "missing required flag --pool");
    };
    let Some(now) = now else {
        return usage_error(json_mode, "missing required flag --now");
    };

    let budgets = match load_budget_inputs(&cfg, &rd, now) {
        Ok(m) => m,
        Err(msg) => return failure(json_mode, "allow", &msg),
    };
    let Some(budget) = budgets.get(&pool) else {
        return failure(json_mode, "allow", &format!("pool '{pool}' not found"));
    };
    let exit = match allow_spend(budget) {
        Ok(()) => 0u8,
        Err(code) => u8::try_from(code).unwrap_or(75),
    };
    if json_mode {
        match serde_json::to_string(budget) {
            Ok(line) => println!("{line}"),
            Err(e) => return failure(json_mode, "allow", &e.to_string()),
        }
    } else {
        let state = if exit == 0 { "allow" } else { "brake" };
        println!(
            "{pool}: {state} verdict={} pct={:.1} expected={:.1} delta={:.1}",
            budget.verdict, budget.pct, budget.expected, budget.delta
        );
    }
    ExitCode::from(exit)
}

fn cmd_pick(args: &[String], mut json_mode: bool) -> ExitCode {
    let (mut machine, mut actions_path, mut jobs_path) = (None, None, None);
    let (mut allowed_lanes, mut needs, mut quiet_hours, mut i) =
        (Vec::new(), Vec::new(), false, 0usize);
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
            "--quiet-hours" => {
                quiet_hours = true;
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
            "--allow-lane" => {
                let Ok(v) = take_val(args, &mut i, "--allow-lane", json_mode) else {
                    return ExitCode::from(2);
                };
                allowed_lanes.push(v.to_string());
            }
            _ if arg.starts_with("--allow-lane=") => {
                let v = &arg["--allow-lane=".len()..];
                if v.trim().is_empty() {
                    return usage_error(json_mode, "missing value for --allow-lane");
                }
                allowed_lanes.push(v.to_string());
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
                "pick",
                &format!("failed to read '{actions_path}': {e}"),
            )
        }
    };
    let actions_val: Value = match serde_json::from_str(&actions_raw) {
        Ok(v) => v,
        Err(e) => return failure(json_mode, "pick", &format!("invalid actions JSON: {e}")),
    };
    let abilities = match AbilitiesIndex::from_json(&actions_val) {
        Ok(idx) => idx,
        Err(e) => return failure(json_mode, "pick", &e.to_string()),
    };

    let jobs_raw = match fs::read_to_string(&jobs_path) {
        Ok(c) => c,
        Err(e) => {
            return failure(
                json_mode,
                "pick",
                &format!("failed to read '{jobs_path}': {e}"),
            )
        }
    };
    let jobs: Vec<NativeJobCandidate> = match serde_json::from_str(&jobs_raw) {
        Ok(j) => j,
        Err(e) => return failure(json_mode, "pick", &format!("invalid jobs JSON: {e}")),
    };

    let decision: PickDecision = match pick_next_job(
        &machine,
        quiet_hours,
        &needs,
        &allowed_lanes,
        &abilities,
        &jobs,
    ) {
        Ok(d) => d,
        Err(e) => return failure(json_mode, "pick", &e.to_string()),
    };
    if json_mode {
        match serde_json::to_string(&decision) {
            Ok(line) => println!("{line}"),
            Err(e) => return failure(json_mode, "pick", &e.to_string()),
        }
    } else {
        match &decision {
            PickDecision::Picked {
                job_id,
                lane,
                model,
            } => println!("picked {job_id} lane={lane} model={model}"),
            PickDecision::NoBudget { tried_lanes, .. } => {
                println!("no_budget tried_lanes={}", tried_lanes.join(","))
            }
            PickDecision::EmptyQueue { .. } => println!("empty_queue"),
            PickDecision::UnmetNeeds {
                job_id, missing, ..
            } => println!("unmet_needs {job_id} missing={}", missing.join(",")),
        }
    }
    ExitCode::from(u8::try_from(decision.exit_code()).unwrap_or(1))
}

fn cmd_classify(args: &[String], mut json_mode: bool) -> ExitCode {
    let (mut outcome, mut failure_mode, mut i) = (None, None, 0usize);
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
            "--outcome" => {
                let Ok(v) = take_val(args, &mut i, "--outcome", json_mode) else {
                    return ExitCode::from(2);
                };
                outcome = Some(v.to_string());
            }
            _ if arg.starts_with("--outcome=") => {
                let v = &arg["--outcome=".len()..];
                if v.trim().is_empty() {
                    return usage_error(json_mode, "missing value for --outcome");
                }
                outcome = Some(v.to_string());
                i += 1;
            }
            "--failure-mode" => {
                let Ok(v) = take_val(args, &mut i, "--failure-mode", json_mode) else {
                    return ExitCode::from(2);
                };
                failure_mode = Some(v.to_string());
            }
            _ if arg.starts_with("--failure-mode=") => {
                let v = &arg["--failure-mode=".len()..];
                if v.trim().is_empty() {
                    return usage_error(json_mode, "missing value for --failure-mode");
                }
                failure_mode = Some(v.to_string());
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
    let Some(outcome) = outcome else {
        return usage_error(json_mode, "missing required flag --outcome");
    };
    let class = classify_done_card(&outcome, failure_mode.as_deref());
    let payload = json!({ "outcome": outcome, "failure_mode": failure_mode, "class": class });
    if json_mode {
        println!("{payload}");
    } else {
        println!(
            "class={} outcome={}",
            payload["class"].as_str().unwrap_or(""),
            payload["outcome"].as_str().unwrap_or("")
        );
    }
    ExitCode::SUCCESS
}

fn take_i64(args: &[String], i: &mut usize, flag: &str, json_mode: bool) -> Result<i64, ExitCode> {
    let Some(val) = args.get(*i + 1).filter(|v| !v.trim().is_empty()) else {
        return Err(usage_error(json_mode, &format!("missing value for {flag}")));
    };
    let Ok(parsed) = val.parse::<i64>() else {
        return Err(usage_error(
            json_mode,
            &format!("invalid {flag} integer '{val}'"),
        ));
    };
    *i += 2;
    Ok(parsed)
}

fn parse_ghq_kind(raw: &str) -> Option<GhqKind> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "issue" => Some(GhqKind::Issue),
        "comment" => Some(GhqKind::Comment),
        "label" => Some(GhqKind::Label),
        "milestone" => Some(GhqKind::Milestone),
        "pull_request" => Some(GhqKind::PullRequest),
        _ => None,
    }
}

fn cmd_ghq_enqueue(args: &[String], mut json_mode: bool) -> ExitCode {
    let mut state_dir: Option<String> = None;
    let mut key: Option<String> = None;
    let mut kind_str: Option<String> = None;
    let mut repo: Option<String> = None;
    let mut payload_path: Option<String> = None;
    let mut now_val: Option<UnixSeconds> = None;
    let mut spacing: i64 = 1;
    let mut i = 0usize;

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
            "--state-dir" => {
                let Ok(v) = take_val(args, &mut i, "--state-dir", json_mode) else {
                    return ExitCode::from(2);
                };
                state_dir = Some(v.to_string());
            }
            _ if arg.starts_with("--state-dir=") => {
                let v = &arg["--state-dir=".len()..];
                if v.trim().is_empty() {
                    return usage_error(json_mode, "missing value for --state-dir");
                }
                state_dir = Some(v.to_string());
                i += 1;
            }
            "--key" => {
                let Ok(v) = take_val(args, &mut i, "--key", json_mode) else {
                    return ExitCode::from(2);
                };
                key = Some(v.to_string());
            }
            _ if arg.starts_with("--key=") => {
                let v = &arg["--key=".len()..];
                if v.trim().is_empty() {
                    return usage_error(json_mode, "missing value for --key");
                }
                key = Some(v.to_string());
                i += 1;
            }
            "--kind" => {
                let Ok(v) = take_val(args, &mut i, "--kind", json_mode) else {
                    return ExitCode::from(2);
                };
                kind_str = Some(v.to_string());
            }
            _ if arg.starts_with("--kind=") => {
                let v = &arg["--kind=".len()..];
                if v.trim().is_empty() {
                    return usage_error(json_mode, "missing value for --kind");
                }
                kind_str = Some(v.to_string());
                i += 1;
            }
            "--repo" => {
                let Ok(v) = take_val(args, &mut i, "--repo", json_mode) else {
                    return ExitCode::from(2);
                };
                repo = Some(v.to_string());
            }
            _ if arg.starts_with("--repo=") => {
                let v = &arg["--repo=".len()..];
                if v.trim().is_empty() {
                    return usage_error(json_mode, "missing value for --repo");
                }
                repo = Some(v.to_string());
                i += 1;
            }
            "--payload" => {
                let Ok(v) = take_val(args, &mut i, "--payload", json_mode) else {
                    return ExitCode::from(2);
                };
                payload_path = Some(v.to_string());
            }
            _ if arg.starts_with("--payload=") => {
                let v = &arg["--payload=".len()..];
                if v.trim().is_empty() {
                    return usage_error(json_mode, "missing value for --payload");
                }
                payload_path = Some(v.to_string());
                i += 1;
            }
            "--now" => {
                let Ok(parsed) = take_i64(args, &mut i, "--now", json_mode) else {
                    return ExitCode::from(2);
                };
                now_val = Some(parsed);
            }
            _ if arg.starts_with("--now=") => {
                let v = &arg["--now=".len()..];
                let Ok(parsed) = v.parse::<UnixSeconds>() else {
                    return usage_error(json_mode, &format!("invalid --now integer '{v}'"));
                };
                now_val = Some(parsed);
                i += 1;
            }
            "--spacing" => {
                let Ok(parsed) = take_i64(args, &mut i, "--spacing", json_mode) else {
                    return ExitCode::from(2);
                };
                if parsed <= 0 {
                    return usage_error(json_mode, "--spacing must be a positive integer");
                }
                spacing = parsed;
            }
            _ if arg.starts_with("--spacing=") => {
                let v = &arg["--spacing=".len()..];
                let Ok(parsed) = v.parse::<i64>() else {
                    return usage_error(json_mode, &format!("invalid --spacing integer '{v}'"));
                };
                if parsed <= 0 {
                    return usage_error(json_mode, "--spacing must be a positive integer");
                }
                spacing = parsed;
                i += 1;
            }
            _ if arg.starts_with('-') => {
                return usage_error(json_mode, &format!("unknown flag '{arg}'"));
            }
            _ => {
                return usage_error(
                    json_mode,
                    &format!("unexpected positional argument '{arg}'"),
                );
            }
        }
    }

    let (Some(state_dir), Some(key), Some(kind_raw), Some(repo), Some(payload_path), Some(now)) =
        (state_dir, key, kind_str, repo, payload_path, now_val)
    else {
        return usage_error(
            json_mode,
            "missing required flags for ghq-enqueue (--state-dir, --key, --kind, --repo, --payload, --now)",
        );
    };
    let Some(kind) = parse_ghq_kind(&kind_raw) else {
        return usage_error(
            json_mode,
            &format!(
                "invalid --kind '{kind_raw}' (expected issue|comment|label|milestone|pull_request)"
            ),
        );
    };
    let raw = match fs::read_to_string(&payload_path) {
        Ok(s) => s,
        Err(e) => {
            return failure(
                json_mode,
                "ghq-enqueue",
                &format!("failed to read '{payload_path}': {e}"),
            )
        }
    };
    let payload: Value = match serde_json::from_str(&raw) {
        Ok(v) => v,
        Err(e) => {
            return failure(
                json_mode,
                "ghq-enqueue",
                &format!("invalid payload JSON: {e}"),
            )
        }
    };

    let store = GhqStore::new(Path::new(&state_dir));
    match store.enqueue_keyed(&key, kind, &repo, payload, spacing, now) {
        Ok(enqueued) => {
            if json_mode {
                println!(
                    "{}",
                    json!({ "enqueued": enqueued, "key": key, "repo": repo })
                );
            } else if enqueued {
                println!("enqueued key={key} repo={repo}");
            } else {
                println!("duplicate key={key} repo={repo}");
            }
            ExitCode::SUCCESS
        }
        Err(e) => failure(json_mode, "ghq-enqueue", &e.to_string()),
    }
}

fn cmd_ghq_claim(args: &[String], mut json_mode: bool) -> ExitCode {
    let mut state_dir: Option<String> = None;
    let mut now_val: Option<UnixSeconds> = None;
    let mut i = 0usize;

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
            "--state-dir" => {
                let Ok(v) = take_val(args, &mut i, "--state-dir", json_mode) else {
                    return ExitCode::from(2);
                };
                state_dir = Some(v.to_string());
            }
            _ if arg.starts_with("--state-dir=") => {
                let v = &arg["--state-dir=".len()..];
                if v.trim().is_empty() {
                    return usage_error(json_mode, "missing value for --state-dir");
                }
                state_dir = Some(v.to_string());
                i += 1;
            }
            "--now" => {
                let Ok(parsed) = take_i64(args, &mut i, "--now", json_mode) else {
                    return ExitCode::from(2);
                };
                now_val = Some(parsed);
            }
            _ if arg.starts_with("--now=") => {
                let v = &arg["--now=".len()..];
                let Ok(parsed) = v.parse::<UnixSeconds>() else {
                    return usage_error(json_mode, &format!("invalid --now integer '{v}'"));
                };
                now_val = Some(parsed);
                i += 1;
            }
            _ if arg.starts_with('-') => {
                return usage_error(json_mode, &format!("unknown flag '{arg}'"));
            }
            _ => {
                return usage_error(
                    json_mode,
                    &format!("unexpected positional argument '{arg}'"),
                );
            }
        }
    }

    let (Some(state_dir), Some(now)) = (state_dir, now_val) else {
        return usage_error(
            json_mode,
            "missing required flags for ghq-claim (--state-dir, --now)",
        );
    };
    let store = GhqStore::new(Path::new(&state_dir));
    match store.claim_due(now) {
        Ok(claimed) => {
            if json_mode {
                println!("{}", json!({ "claimed": claimed }));
            } else if let Some(item) = claimed {
                println!("claimed key={} repo={}", item.key, item.repo);
            } else {
                println!("none");
            }
            ExitCode::SUCCESS
        }
        Err(e) => failure(json_mode, "ghq-claim", &e.to_string()),
    }
}

fn cmd_card_record(args: &[String], mut json_mode: bool) -> ExitCode {
    let mut state_dir: Option<String> = None;
    let mut machine: Option<String> = None;
    let mut card_path: Option<String> = None;
    let mut i = 0usize;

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
            "--state-dir" => {
                let Ok(v) = take_val(args, &mut i, "--state-dir", json_mode) else {
                    return ExitCode::from(2);
                };
                state_dir = Some(v.to_string());
            }
            _ if arg.starts_with("--state-dir=") => {
                let v = &arg["--state-dir=".len()..];
                if v.trim().is_empty() {
                    return usage_error(json_mode, "missing value for --state-dir");
                }
                state_dir = Some(v.to_string());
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
            "--card" => {
                let Ok(v) = take_val(args, &mut i, "--card", json_mode) else {
                    return ExitCode::from(2);
                };
                card_path = Some(v.to_string());
            }
            _ if arg.starts_with("--card=") => {
                let v = &arg["--card=".len()..];
                if v.trim().is_empty() {
                    return usage_error(json_mode, "missing value for --card");
                }
                card_path = Some(v.to_string());
                i += 1;
            }
            _ if arg.starts_with('-') => {
                return usage_error(json_mode, &format!("unknown flag '{arg}'"));
            }
            _ => {
                return usage_error(
                    json_mode,
                    &format!("unexpected positional argument '{arg}'"),
                );
            }
        }
    }

    let (Some(state_dir), Some(machine), Some(card_path)) = (state_dir, machine, card_path) else {
        return usage_error(
            json_mode,
            "missing required flags for card-record (--state-dir, --machine, --card)",
        );
    };
    let card_raw = match fs::read_to_string(&card_path) {
        Ok(s) => s,
        Err(e) => {
            return failure(
                json_mode,
                "card-record",
                &format!("failed to read '{card_path}': {e}"),
            )
        }
    };
    let card: NativeDoneCard = match serde_json::from_str(&card_raw) {
        Ok(c) => c,
        Err(e) => {
            return failure(
                json_mode,
                "card-record",
                &format!("invalid done card JSON: {e}"),
            )
        }
    };
    let store = match NativeLedgerStore::new(Path::new(&state_dir), &machine) {
        Ok(s) => s,
        Err(e) => return failure(json_mode, "card-record", &e.to_string()),
    };
    match store.record_done(&card) {
        Ok(row) => {
            if json_mode {
                println!("{}", json!({ "ok": true, "id": card.id, "row": row }));
            } else {
                println!("recorded {}", card.id);
            }
            ExitCode::SUCCESS
        }
        Err(e) => failure(json_mode, "card-record", &e.to_string()),
    }
}

fn set_once(
    slot: &mut Option<String>,
    value: &str,
    flag: &str,
    json_mode: bool,
) -> Result<(), ExitCode> {
    if value.trim().is_empty() {
        return Err(usage_error(json_mode, &format!("missing value for {flag}")));
    }
    if slot.is_some() {
        return Err(usage_error(json_mode, &format!("duplicate flag {flag}")));
    }
    *slot = Some(value.to_string());
    Ok(())
}

fn cmd_actions(args: &[String], mut json_mode: bool) -> ExitCode {
    let mut pipeline_dir: Option<String> = None;
    let mut machine: Option<String> = None;
    let mut i = 0usize;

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
            "--pipeline" => {
                let Ok(v) = take_val(args, &mut i, "--pipeline", json_mode) else {
                    return ExitCode::from(2);
                };
                if let Err(code) = set_once(&mut pipeline_dir, v, "--pipeline", json_mode) {
                    return code;
                }
            }
            _ if arg.starts_with("--pipeline=") => {
                let v = &arg["--pipeline=".len()..];
                if let Err(code) = set_once(&mut pipeline_dir, v, "--pipeline", json_mode) {
                    return code;
                }
                i += 1;
            }
            "--machine" => {
                let Ok(v) = take_val(args, &mut i, "--machine", json_mode) else {
                    return ExitCode::from(2);
                };
                if let Err(code) = set_once(&mut machine, v, "--machine", json_mode) {
                    return code;
                }
            }
            _ if arg.starts_with("--machine=") => {
                let v = &arg["--machine=".len()..];
                if let Err(code) = set_once(&mut machine, v, "--machine", json_mode) {
                    return code;
                }
                i += 1;
            }
            _ if arg.starts_with('-') => {
                return usage_error(json_mode, &format!("unknown flag '{arg}'"));
            }
            _ => {
                return usage_error(
                    json_mode,
                    &format!("unexpected positional argument '{arg}'"),
                );
            }
        }
    }

    let Some(pipeline_dir) = pipeline_dir else {
        return usage_error(json_mode, "missing required flag for actions (--pipeline)");
    };

    let bundle = match load_native_actions_from_root(Path::new(&pipeline_dir), machine.as_deref()) {
        Ok(b) => b,
        Err(e) => return failure(json_mode, "actions", &e.to_string()),
    };

    let mut services_set = BTreeSet::new();
    for entry in &bundle.abilities.entries {
        for svc in &entry.first {
            services_set.insert(svc.clone());
        }
    }
    for model_map in bundle.abilities.models.values() {
        for svc in model_map.keys() {
            services_set.insert(svc.clone());
        }
    }
    let services: Vec<String> = services_set.into_iter().collect();
    let models_configured =
        usize::from(bundle.fleet_models.qwen.is_some()) + bundle.fleet_models.claudeapi.len();

    if json_mode {
        println!(
            "{}",
            json!({
                "ok": true,
                "canonical_machine": bundle.canonical_machine,
                "default_window": bundle.windows.default_window,
                "service_windows": bundle.windows.service_windows,
                "machine_windows": bundle.windows.machine_windows,
                "services": services,
                "models_configured": models_configured,
            })
        );
    } else {
        let machine_label = bundle.canonical_machine.as_deref().unwrap_or("none");
        println!(
            "machine={machine_label} default_window={} services={} models_configured={models_configured}",
            bundle.windows.default_window,
            services.join(",")
        );
    }
    ExitCode::SUCCESS
}

fn cmd_window(args: &[String], mut json_mode: bool) -> ExitCode {
    let mut config_path: Option<String> = None;
    let mut service: Option<String> = None;
    let mut machine: Option<String> = None;
    let mut i = 0usize;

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
            "--config" => {
                let Ok(v) = take_val(args, &mut i, "--config", json_mode) else {
                    return ExitCode::from(2);
                };
                if let Err(code) = set_once(&mut config_path, v, "--config", json_mode) {
                    return code;
                }
            }
            _ if arg.starts_with("--config=") => {
                let v = &arg["--config=".len()..];
                if let Err(code) = set_once(&mut config_path, v, "--config", json_mode) {
                    return code;
                }
                i += 1;
            }
            "--service" => {
                let Ok(v) = take_val(args, &mut i, "--service", json_mode) else {
                    return ExitCode::from(2);
                };
                if let Err(code) = set_once(&mut service, v, "--service", json_mode) {
                    return code;
                }
            }
            _ if arg.starts_with("--service=") => {
                let v = &arg["--service=".len()..];
                if let Err(code) = set_once(&mut service, v, "--service", json_mode) {
                    return code;
                }
                i += 1;
            }
            "--machine" => {
                let Ok(v) = take_val(args, &mut i, "--machine", json_mode) else {
                    return ExitCode::from(2);
                };
                if let Err(code) = set_once(&mut machine, v, "--machine", json_mode) {
                    return code;
                }
            }
            _ if arg.starts_with("--machine=") => {
                let v = &arg["--machine=".len()..];
                if let Err(code) = set_once(&mut machine, v, "--machine", json_mode) {
                    return code;
                }
                i += 1;
            }
            _ if arg.starts_with('-') => {
                return usage_error(json_mode, &format!("unknown flag '{arg}'"));
            }
            _ => {
                return usage_error(
                    json_mode,
                    &format!("unexpected positional argument '{arg}'"),
                );
            }
        }
    }

    let (Some(config_path), Some(service)) = (config_path, service) else {
        return usage_error(
            json_mode,
            "missing required flags for window (--config, --service)",
        );
    };
    if !KNOWN_SERVICES.contains(&service.as_str()) {
        return usage_error(
            json_mode,
            &format!(
                "unknown service '{service}' (expected one of {})",
                KNOWN_SERVICES.join(", ")
            ),
        );
    }

    let raw = match fs::read_to_string(&config_path) {
        Ok(s) => s,
        Err(e) => {
            return failure(
                json_mode,
                "window",
                &format!("failed to read '{config_path}': {e}"),
            )
        }
    };
    let cfg: Value = match serde_json::from_str(&raw) {
        Ok(v) => v,
        Err(e) => return failure(json_mode, "window", &format!("invalid config JSON: {e}")),
    };
    let windows = match parse_live_context_windows(&cfg) {
        Ok(w) => w,
        Err(e) => return failure(json_mode, "window", &e.to_string()),
    };
    let window_tokens = windows.window_for(&service, machine.as_deref());

    if json_mode {
        println!(
            "{}",
            json!({
                "ok": true,
                "service": service,
                "machine": machine,
                "window_tokens": window_tokens,
            })
        );
    } else {
        let machine_label = machine.as_deref().unwrap_or("none");
        println!("service={service} machine={machine_label} window_tokens={window_tokens}");
    }
    ExitCode::SUCCESS
}

fn cmd_status(args: &[String], mut json_mode: bool) -> ExitCode {
    let mut state_dir: Option<String> = None;
    let mut loadouts_path: Option<String> = None;
    let mut now_val: Option<UnixSeconds> = None;
    let mut stale_after_raw: Option<String> = None;
    let mut i = 0usize;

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
            "--state-dir" => {
                let Ok(v) = take_val(args, &mut i, "--state-dir", json_mode) else {
                    return ExitCode::from(2);
                };
                if let Err(code) = set_once(&mut state_dir, v, "--state-dir", json_mode) {
                    return code;
                }
            }
            _ if arg.starts_with("--state-dir=") => {
                let v = &arg["--state-dir=".len()..];
                if let Err(code) = set_once(&mut state_dir, v, "--state-dir", json_mode) {
                    return code;
                }
                i += 1;
            }
            "--loadouts" => {
                let Ok(v) = take_val(args, &mut i, "--loadouts", json_mode) else {
                    return ExitCode::from(2);
                };
                if let Err(code) = set_once(&mut loadouts_path, v, "--loadouts", json_mode) {
                    return code;
                }
            }
            _ if arg.starts_with("--loadouts=") => {
                let v = &arg["--loadouts=".len()..];
                if let Err(code) = set_once(&mut loadouts_path, v, "--loadouts", json_mode) {
                    return code;
                }
                i += 1;
            }
            "--now" => {
                let Ok(parsed) = take_i64(args, &mut i, "--now", json_mode) else {
                    return ExitCode::from(2);
                };
                if now_val.replace(parsed).is_some() {
                    return usage_error(json_mode, "duplicate flag --now");
                }
            }
            _ if arg.starts_with("--now=") => {
                let v = &arg["--now=".len()..];
                let Ok(parsed) = v.parse::<UnixSeconds>() else {
                    return usage_error(json_mode, &format!("invalid --now integer '{v}'"));
                };
                if now_val.replace(parsed).is_some() {
                    return usage_error(json_mode, "duplicate flag --now");
                }
                i += 1;
            }
            "--stale-after" => {
                let Ok(v) = take_val(args, &mut i, "--stale-after", json_mode) else {
                    return ExitCode::from(2);
                };
                if let Err(code) = set_once(&mut stale_after_raw, v, "--stale-after", json_mode) {
                    return code;
                }
            }
            _ if arg.starts_with("--stale-after=") => {
                let v = &arg["--stale-after=".len()..];
                if let Err(code) = set_once(&mut stale_after_raw, v, "--stale-after", json_mode) {
                    return code;
                }
                i += 1;
            }
            _ if arg.starts_with('-') => {
                return usage_error(json_mode, &format!("unknown flag '{arg}'"));
            }
            _ => {
                return usage_error(
                    json_mode,
                    &format!("unexpected positional argument '{arg}'"),
                );
            }
        }
    }

    let (Some(state_dir), Some(now)) = (state_dir, now_val) else {
        return usage_error(
            json_mode,
            "missing required flags for status (--state-dir, --now)",
        );
    };
    let stale_after = match stale_after_raw {
        Some(ref raw) => match raw.parse::<i64>() {
            Ok(s) if s > 0 => s,
            _ => return usage_error(json_mode, "--stale-after must be a positive integer"),
        },
        None => DEFAULT_STALE_RUN_SECS,
    };
    let loadouts: Option<Vec<MachineLoadout>> = match loadouts_path {
        Some(ref path) => {
            let raw = match fs::read_to_string(path) {
                Ok(s) => s,
                Err(e) => {
                    return failure(
                        json_mode,
                        "status",
                        &format!("failed to read '{path}': {e}"),
                    );
                }
            };
            match serde_json::from_str(&raw) {
                Ok(v) => Some(v),
                Err(e) => {
                    return failure(json_mode, "status", &format!("invalid loadouts JSON: {e}"));
                }
            }
        }
        None => None,
    };

    let loadouts_slice = loadouts.as_deref();
    match inspect_fleet_status(Path::new(&state_dir), loadouts_slice, now, stale_after) {
        Ok(report) => {
            if json_mode {
                match serde_json::to_string(&report) {
                    Ok(line) => println!("{line}"),
                    Err(e) => return failure(json_mode, "status", &e.to_string()),
                }
            } else {
                println!(
                    "machines={} active={} stale={} completed={} failed_done={}",
                    report.scanned_machines.len(),
                    report.active_jobs.len(),
                    report.stale_count,
                    report.completed_count,
                    report.failed_done_count
                );
            }
            ExitCode::SUCCESS
        }
        Err(e) => failure(json_mode, "status", &e.to_string()),
    }
}

fn cmd_run_lane(args: &[String], mut json_mode: bool) -> ExitCode {
    let mut machine: Option<String> = None;
    let mut actions_path: Option<String> = None;
    let mut job_path: Option<String> = None;
    let mut picked_lane: Option<String> = None;
    let mut picked_model: Option<String> = None;
    let mut picked_job_id: Option<String> = None;
    let mut pools_path: Option<String> = None;
    let mut readings_path: Option<String> = None;
    let mut now_val: Option<UnixSeconds> = None;
    let mut allowed_lanes = Vec::new();
    let mut needs = Vec::new();
    let mut quiet_hours = false;
    let mut allow_repick = false;
    let mut i = 0usize;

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
            "--quiet-hours" => {
                quiet_hours = true;
                i += 1;
            }
            "--allow-repick" => {
                allow_repick = true;
                i += 1;
            }
            "--machine" => {
                let Ok(v) = take_val(args, &mut i, "--machine", json_mode) else {
                    return ExitCode::from(2);
                };
                if let Err(code) = set_once(&mut machine, v, "--machine", json_mode) {
                    return code;
                }
            }
            _ if arg.starts_with("--machine=") => {
                let v = &arg["--machine=".len()..];
                if let Err(code) = set_once(&mut machine, v, "--machine", json_mode) {
                    return code;
                }
                i += 1;
            }
            "--actions" => {
                let Ok(v) = take_val(args, &mut i, "--actions", json_mode) else {
                    return ExitCode::from(2);
                };
                if let Err(code) = set_once(&mut actions_path, v, "--actions", json_mode) {
                    return code;
                }
            }
            _ if arg.starts_with("--actions=") => {
                let v = &arg["--actions=".len()..];
                if let Err(code) = set_once(&mut actions_path, v, "--actions", json_mode) {
                    return code;
                }
                i += 1;
            }
            "--job" => {
                let Ok(v) = take_val(args, &mut i, "--job", json_mode) else {
                    return ExitCode::from(2);
                };
                if let Err(code) = set_once(&mut job_path, v, "--job", json_mode) {
                    return code;
                }
            }
            _ if arg.starts_with("--job=") => {
                let v = &arg["--job=".len()..];
                if let Err(code) = set_once(&mut job_path, v, "--job", json_mode) {
                    return code;
                }
                i += 1;
            }
            "--picked-lane" => {
                let Ok(v) = take_val(args, &mut i, "--picked-lane", json_mode) else {
                    return ExitCode::from(2);
                };
                if let Err(code) = set_once(&mut picked_lane, v, "--picked-lane", json_mode) {
                    return code;
                }
            }
            _ if arg.starts_with("--picked-lane=") => {
                let v = &arg["--picked-lane=".len()..];
                if let Err(code) = set_once(&mut picked_lane, v, "--picked-lane", json_mode) {
                    return code;
                }
                i += 1;
            }
            "--picked-model" => {
                let Ok(v) = take_val(args, &mut i, "--picked-model", json_mode) else {
                    return ExitCode::from(2);
                };
                if let Err(code) = set_once(&mut picked_model, v, "--picked-model", json_mode) {
                    return code;
                }
            }
            _ if arg.starts_with("--picked-model=") => {
                let v = &arg["--picked-model=".len()..];
                if let Err(code) = set_once(&mut picked_model, v, "--picked-model", json_mode) {
                    return code;
                }
                i += 1;
            }
            "--picked-job-id" => {
                let Ok(v) = take_val(args, &mut i, "--picked-job-id", json_mode) else {
                    return ExitCode::from(2);
                };
                if let Err(code) = set_once(&mut picked_job_id, v, "--picked-job-id", json_mode) {
                    return code;
                }
            }
            _ if arg.starts_with("--picked-job-id=") => {
                let v = &arg["--picked-job-id=".len()..];
                if let Err(code) = set_once(&mut picked_job_id, v, "--picked-job-id", json_mode) {
                    return code;
                }
                i += 1;
            }
            "--pools" => {
                let Ok(v) = take_val(args, &mut i, "--pools", json_mode) else {
                    return ExitCode::from(2);
                };
                if let Err(code) = set_once(&mut pools_path, v, "--pools", json_mode) {
                    return code;
                }
            }
            _ if arg.starts_with("--pools=") => {
                let v = &arg["--pools=".len()..];
                if let Err(code) = set_once(&mut pools_path, v, "--pools", json_mode) {
                    return code;
                }
                i += 1;
            }
            "--readings" => {
                let Ok(v) = take_val(args, &mut i, "--readings", json_mode) else {
                    return ExitCode::from(2);
                };
                if let Err(code) = set_once(&mut readings_path, v, "--readings", json_mode) {
                    return code;
                }
            }
            _ if arg.starts_with("--readings=") => {
                let v = &arg["--readings=".len()..];
                if let Err(code) = set_once(&mut readings_path, v, "--readings", json_mode) {
                    return code;
                }
                i += 1;
            }
            "--now" => {
                let Ok(parsed) = take_i64(args, &mut i, "--now", json_mode) else {
                    return ExitCode::from(2);
                };
                if now_val.replace(parsed).is_some() {
                    return usage_error(json_mode, "duplicate flag --now");
                }
            }
            _ if arg.starts_with("--now=") => {
                let v = &arg["--now=".len()..];
                let Ok(parsed) = v.parse::<UnixSeconds>() else {
                    return usage_error(json_mode, &format!("invalid --now integer '{v}'"));
                };
                if now_val.replace(parsed).is_some() {
                    return usage_error(json_mode, "duplicate flag --now");
                }
                i += 1;
            }
            "--allow-lane" => {
                let Ok(v) = take_val(args, &mut i, "--allow-lane", json_mode) else {
                    return ExitCode::from(2);
                };
                allowed_lanes.push(v.to_string());
            }
            _ if arg.starts_with("--allow-lane=") => {
                let v = &arg["--allow-lane=".len()..];
                if v.trim().is_empty() {
                    return usage_error(json_mode, "missing value for --allow-lane");
                }
                allowed_lanes.push(v.to_string());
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
                return usage_error(json_mode, &format!("unknown flag '{arg}'"));
            }
            _ => {
                return usage_error(
                    json_mode,
                    &format!("unexpected positional argument '{arg}'"),
                );
            }
        }
    }

    let (machine, actions_path, job_path) = match (machine, actions_path, job_path) {
        (Some(m), Some(a), Some(j)) => (m, a, j),
        _ => {
            return usage_error(
                json_mode,
                "missing required flags for run-lane (--machine, --actions, --job)",
            );
        }
    };

    if picked_lane.is_some() != picked_model.is_some() {
        return usage_error(
            json_mode,
            "--picked-lane and --picked-model must be passed together",
        );
    }
    let any_pool_arg = pools_path.is_some() || readings_path.is_some();
    let all_pool_args = pools_path.is_some() && readings_path.is_some() && now_val.is_some();
    if any_pool_arg && !all_pool_args {
        return usage_error(
            json_mode,
            "--pools, --readings, and --now must all be provided together",
        );
    }

    let actions_raw = match fs::read_to_string(&actions_path) {
        Ok(s) => s,
        Err(e) => {
            return failure(
                json_mode,
                "run-lane",
                &format!("failed to read '{actions_path}': {e}"),
            );
        }
    };
    let actions_val: Value = match serde_json::from_str(&actions_raw) {
        Ok(v) => v,
        Err(e) => return failure(json_mode, "run-lane", &format!("invalid actions JSON: {e}")),
    };
    let abilities = match AbilitiesIndex::from_json(&actions_val) {
        Ok(idx) => idx,
        Err(e) => return failure(json_mode, "run-lane", &e.to_string()),
    };

    let job_raw = match fs::read_to_string(&job_path) {
        Ok(s) => s,
        Err(e) => {
            return failure(
                json_mode,
                "run-lane",
                &format!("failed to read '{job_path}': {e}"),
            );
        }
    };
    let job: NativeJobCandidate = match serde_json::from_str(&job_raw) {
        Ok(j) => j,
        Err(e) => return failure(json_mode, "run-lane", &format!("invalid job JSON: {e}")),
    };

    let budgets = match (pools_path, readings_path, now_val) {
        (Some(cfg), Some(rd), Some(now)) => match load_budget_inputs(&cfg, &rd, now) {
            Ok(b) => b,
            Err(msg) => return failure(json_mode, "run-lane", &msg),
        },
        _ => BTreeMap::new(),
    };

    let picked = match (picked_lane, picked_model) {
        (Some(lane), Some(model)) => Some(PickedLaneLock {
            job_id: picked_job_id.unwrap_or_else(|| job.id.clone()),
            lane,
            model,
        }),
        _ => None,
    };

    let req = PickedLaneRunRequest {
        machine,
        quiet_hours,
        machine_needs: needs,
        allowed_lanes,
        job,
        picked,
        allow_repick_on_brake: allow_repick,
    };

    match resolve_picked_lane_run(&req, &abilities, &budgets) {
        Ok(decision) => {
            let exit = u8::try_from(decision.exit_code()).unwrap_or(1);
            if json_mode {
                match serde_json::to_string(&decision) {
                    Ok(line) => println!("{line}"),
                    Err(e) => return failure(json_mode, "run-lane", &e.to_string()),
                }
            } else {
                match &decision {
                    PickedLaneDecision::HonouredPicked {
                        job_id,
                        lane,
                        model,
                    } => println!("honoured {job_id} lane={lane} model={model}"),
                    PickedLaneDecision::BrakedPickedLane {
                        job_id,
                        picked_lane,
                        reason,
                    } => println!("braked {job_id} lane={picked_lane} ({reason})"),
                    PickedLaneDecision::Repicked { decision } => {
                        println!("repicked exit={}", decision.exit_code());
                    }
                    PickedLaneDecision::FreshPicked { decision } => {
                        println!("fresh_picked exit={}", decision.exit_code());
                    }
                }
            }
            ExitCode::from(exit)
        }
        Err(e) => failure(json_mode, "run-lane", &e.to_string()),
    }
}
