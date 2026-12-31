//! CLI faces for `switchboard workloop` (`readiness`, `backlog`, `packet`, `replay`, `prep`, `sky-pricing`).

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use serde::de::DeserializeOwned;
use switchboard_core::error::{CoreError, ErrorBody, ErrorCode};
use switchboard_core::github::Issue;
use switchboard_core::roadmap::graph::SpecFile;
use switchboard_core::rules::Role;
use switchboard_core::workloop::backlog::plan_backlog;
use switchboard_core::workloop::outer::{run_replay_bench, ReplayFixture};
use switchboard_core::workloop::packet::{
    build_catch_up_packet, extract_code_map_snippet, PacketInputs,
};
use switchboard_core::workloop::prep::{compile_prep_star_with_window, PrepNodeInput};
use switchboard_core::workloop::queue::{
    order_by_prefix, plan_overnight_shift, OvernightShiftWindow,
};
use switchboard_core::workloop::readiness::{evaluate_readiness, ReadinessLevel};
use switchboard_core::workloop::sky_readiness::{
    annotate_sky_readiness, price_longest_chain, ChainPricingConfig,
};
use switchboard_core::workloop::StarSpec;

const DEFAULT_WINDOW_TOKENS: usize = 32_768;
const DEFAULT_SHARE_PCT: u8 = 50;

/// Entry point dispatched by `main`.
///
/// Returns `None` when help/version flags are present or the command word is not
/// `"workloop"`, letting the top-level CLI handle them.
pub fn command(argv: &[String]) -> Option<ExitCode> {
    if argv.is_empty() {
        return None;
    }
    if argv[0] == "help"
        || argv
            .iter()
            .any(|a| matches!(a.as_str(), "--help" | "-h" | "--version" | "-V"))
    {
        return None;
    }

    let json = argv.iter().any(|a| a == "--json");
    let wl_index = find_workloop_command_index(argv)?;

    if let Err(msg) = validate_prefix_global_flags(&argv[..wl_index]) {
        return Some(emit_usage_error(&msg, json));
    }
    if let Err(msg) = validate_role_flag(argv) {
        return Some(emit_usage_error(&msg, json));
    }

    let after_wl = &argv[wl_index + 1..];
    let Some((sub_rel_idx, subcommand)) = first_subcommand_token(after_wl) else {
        if let Err(msg) = validate_prefix_global_flags(after_wl) {
            return Some(emit_usage_error(&msg, json));
        }
        return Some(emit_usage_error(
            "missing workloop subcommand (expected: readiness, backlog, packet, replay, prep, sky-pricing)",
            json,
        ));
    };

    if let Err(msg) = validate_prefix_global_flags(&after_wl[..sub_rel_idx]) {
        return Some(emit_usage_error(&msg, json));
    }
    let sub_args = &after_wl[sub_rel_idx + 1..];

    match subcommand.as_str() {
        "readiness" => Some(cmd_readiness(sub_args, json)),
        "backlog" => Some(cmd_backlog(sub_args, json)),
        "packet" => Some(cmd_packet(sub_args, json)),
        "replay" => Some(cmd_replay(sub_args, json)),
        "prep" => Some(cmd_prep(sub_args, json)),
        "sky-pricing" => Some(cmd_sky_pricing(sub_args, json)),
        other => Some(emit_usage_error(
            &format!(
                "unknown workloop subcommand '{other}' (expected: readiness, backlog, packet, replay, prep, sky-pricing)"
            ),
            json,
        )),
    }
}

/// Locates `"workloop"` when it is the top-level command word (allowing global flags
/// or even an unknown `--flag` before `"workloop"` so we emit a clean exit-2 error
/// instead of misinterpreting `"workloop"` as a flag value).
fn find_workloop_command_index(argv: &[String]) -> Option<usize> {
    let mut i = 0;
    while i < argv.len() {
        let arg = &argv[i];
        if arg == "--json" {
            i += 1;
            continue;
        }
        if arg == "--role" {
            if i + 1 < argv.len() && argv[i + 1] != "workloop" && !argv[i + 1].starts_with('-') {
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
        return (arg == "workloop").then_some(i);
    }
    None
}

fn first_subcommand_token(argv: &[String]) -> Option<(usize, String)> {
    let mut i = 0;
    while i < argv.len() {
        let arg = &argv[i];
        if arg == "--json" {
            i += 1;
            continue;
        }
        if arg == "--role" {
            i += 2;
            continue;
        }
        if arg.starts_with("--role=") {
            i += 1;
            continue;
        }
        if arg.starts_with('-') {
            return None;
        }
        return Some((i, arg.clone()));
    }
    None
}

fn validate_prefix_global_flags(argv: &[String]) -> Result<(), String> {
    let mut i = 0;
    while i < argv.len() {
        let arg = &argv[i];
        if arg == "--json" {
            i += 1;
            continue;
        }
        if arg == "--role" {
            let val = argv
                .get(i + 1)
                .map(|s| s.trim())
                .filter(|s| !s.is_empty() && !s.starts_with('-'));
            if val.is_none() {
                return Err("flag --role requires a non-empty value".to_string());
            }
            i += 2;
            continue;
        }
        if let Some(val) = arg.strip_prefix("--role=") {
            if val.trim().is_empty() {
                return Err("flag --role requires a non-empty value".to_string());
            }
            i += 1;
            continue;
        }
        return Err(format!("unknown flag '{arg}'"));
    }
    Ok(())
}

fn validate_role_flag(argv: &[String]) -> Result<(), String> {
    let mut i = 0;
    while i < argv.len() {
        let arg = &argv[i];
        if arg == "--role" {
            let val = argv
                .get(i + 1)
                .map(|s| s.trim())
                .filter(|s| !s.is_empty() && !s.starts_with('-'));
            let Some(role) = val else {
                return Err("flag --role requires a non-empty value".to_string());
            };
            if Role::parse(role).is_none() {
                return Err(format!("invalid --role '{role}'"));
            }
            i += 2;
            continue;
        }
        if let Some(val) = arg.strip_prefix("--role=") {
            if val.trim().is_empty() {
                return Err("flag --role requires a non-empty value".to_string());
            }
            if Role::parse(val.trim()).is_none() {
                return Err(format!("invalid --role '{}'", val.trim()));
            }
        }
        i += 1;
    }
    Ok(())
}

fn validate_subcommand_args(argv: &[String], allowed_value_flags: &[&str]) -> Result<(), String> {
    let mut seen = BTreeSet::new();
    let mut i = 0;
    while i < argv.len() {
        let arg = &argv[i];
        if arg == "--json" {
            i += 1;
            continue;
        }
        if arg == "--role" {
            i += 2;
            continue;
        }
        if arg.starts_with("--role=") {
            i += 1;
            continue;
        }
        if arg.starts_with('-') {
            let (name, inline_val) = match arg.split_once('=') {
                Some((n, v)) => (n, Some(v)),
                None => (arg.as_str(), None),
            };
            if !allowed_value_flags.contains(&name) {
                return Err(format!("unknown flag '{name}'"));
            }
            if !seen.insert(name.to_string()) {
                return Err(format!("duplicate flag '{name}'"));
            }
            match inline_val {
                Some(v) if !v.is_empty() => i += 1,
                Some(_) => return Err(format!("missing value for flag '{name}'")),
                None => {
                    let next = argv.get(i + 1).filter(|v| !v.starts_with('-'));
                    if next.is_none() {
                        return Err(format!("missing value for flag '{name}'"));
                    }
                    i += 2;
                }
            }
            continue;
        }
        return Err(format!("unexpected positional argument '{arg}'"));
    }
    Ok(())
}

fn flag_value(argv: &[String], name: &str) -> Option<String> {
    let mut i = 0;
    while i < argv.len() {
        let arg = &argv[i];
        if arg == name {
            return argv.get(i + 1).filter(|v| !v.starts_with('-')).cloned();
        }
        if let Some(rest) = arg.strip_prefix(name) {
            if let Some(val) = rest.strip_prefix('=') {
                return Some(val.to_string());
            }
        }
        i += 1;
    }
    None
}

fn parse_usize_flag(argv: &[String], name: &str, default: usize) -> Result<usize, String> {
    match flag_value(argv, name) {
        None => Ok(default),
        Some(raw) => raw
            .parse::<usize>()
            .map_err(|_| format!("invalid value '{raw}' for {name}: expected unsigned integer")),
    }
}

fn parse_u8_flag(argv: &[String], name: &str, default: u8) -> Result<u8, String> {
    match flag_value(argv, name) {
        None => Ok(default),
        Some(raw) => raw
            .parse::<u8>()
            .map_err(|_| format!("invalid value '{raw}' for {name}: expected integer 0..=255")),
    }
}

fn emit_usage_error(message: &str, json: bool) -> ExitCode {
    if json {
        let body = ErrorBody::new(ErrorCode::Usage, message.to_string());
        println!("{}", serde_json::json!({ "error": body }));
    } else {
        eprintln!("{message}");
    }
    ExitCode::from(2)
}

fn emit_core_error(err: &CoreError, json: bool) -> ExitCode {
    if json {
        let body = ErrorBody::from(err);
        println!("{}", serde_json::json!({ "error": body }));
    } else {
        eprintln!("{err}");
    }
    ExitCode::from(1)
}

fn read_json_file<T: DeserializeOwned>(path: &str) -> Result<T, CoreError> {
    let content = fs::read_to_string(path)
        .map_err(|e| CoreError::Io(format!("failed to read '{path}': {e}")))?;
    serde_json::from_str(&content)
        .map_err(|e| CoreError::Parse(format!("failed to parse JSON in '{path}': {e}")))
}

fn read_stars_one_or_many(path: &str) -> Result<Vec<StarSpec>, CoreError> {
    let content = fs::read_to_string(path)
        .map_err(|e| CoreError::Io(format!("failed to read '{path}': {e}")))?;
    if let Ok(list) = serde_json::from_str::<Vec<StarSpec>>(&content) {
        return Ok(list);
    }
    let single: StarSpec = serde_json::from_str(&content)
        .map_err(|e| CoreError::Parse(format!("failed to parse stars JSON in '{path}': {e}")))?;
    Ok(vec![single])
}

fn cmd_readiness(argv: &[String], json: bool) -> ExitCode {
    if let Err(msg) = validate_subcommand_args(argv, &["--stars", "--window-tokens", "--share-pct"])
    {
        return emit_usage_error(&msg, json);
    }
    let Some(stars_path) = flag_value(argv, "--stars") else {
        return emit_usage_error("missing required flag --stars <stars.json>", json);
    };
    let window_tokens = match parse_usize_flag(argv, "--window-tokens", DEFAULT_WINDOW_TOKENS) {
        Ok(v) => v,
        Err(msg) => return emit_usage_error(&msg, json),
    };
    let share_pct = match parse_u8_flag(argv, "--share-pct", DEFAULT_SHARE_PCT) {
        Ok(v) => v,
        Err(msg) => return emit_usage_error(&msg, json),
    };

    let stars = match read_stars_one_or_many(&stars_path) {
        Ok(s) => s,
        Err(e) => return emit_core_error(&e, json),
    };

    let reports: Vec<_> = stars
        .iter()
        .map(|star| evaluate_readiness(star, window_tokens, share_pct))
        .collect();
    let ready_local = reports
        .iter()
        .filter(|r| r.level == ReadinessLevel::ReadyLocal)
        .count();

    if json {
        println!(
            "{}",
            serde_json::json!({
                "reports": reports,
                "ready_local": ready_local,
            })
        );
    } else {
        for (star, report) in stars.iter().zip(reports.iter()) {
            println!(
                "{}: {:?} ({}/{} bytes)",
                star.star_id(),
                report.level,
                report.brief_bytes,
                report.size_cap_bytes
            );
        }
    }

    ExitCode::SUCCESS
}

fn default_open_issue(star: &StarSpec) -> Issue {
    Issue {
        number: star.issue,
        title: star.title.clone(),
        state: "open".to_string(),
        labels: Vec::new(),
        milestone: None,
        body: star.brief.clone(),
        closed_by_pr: None,
    }
}

fn cmd_backlog(argv: &[String], json: bool) -> ExitCode {
    if let Err(msg) = validate_subcommand_args(
        argv,
        &["--stars", "--issues", "--shift-hour", "--window-tokens"],
    ) {
        return emit_usage_error(&msg, json);
    }
    let Some(stars_path) = flag_value(argv, "--stars") else {
        return emit_usage_error("missing required flag --stars <stars.json>", json);
    };
    let issues_path = flag_value(argv, "--issues");
    let window_tokens = match parse_usize_flag(argv, "--window-tokens", DEFAULT_WINDOW_TOKENS) {
        Ok(v) => v,
        Err(msg) => return emit_usage_error(&msg, json),
    };
    let shift_hour = match flag_value(argv, "--shift-hour") {
        None => None,
        Some(raw) => match raw.parse::<u8>() {
            Ok(h) if h < 24 => Some(h),
            _ => {
                return emit_usage_error(
                    &format!("invalid value '{raw}' for --shift-hour: expected 0..=23"),
                    json,
                );
            }
        },
    };

    let stars: Vec<StarSpec> = match read_json_file(&stars_path) {
        Ok(s) => s,
        Err(e) => return emit_core_error(&e, json),
    };
    let issues: Vec<Issue> = match issues_path {
        Some(path) => match read_json_file(&path) {
            Ok(list) => list,
            Err(e) => return emit_core_error(&e, json),
        },
        None => stars.iter().map(default_open_issue).collect(),
    };

    let plan = plan_backlog(&stars, &issues, &[], &BTreeSet::new());
    let ordered_ready = order_by_prefix(&plan.ready);
    let shift = shift_hour.map(|hour| {
        plan_overnight_shift(
            &ordered_ready,
            OvernightShiftWindow::default(),
            hour,
            window_tokens,
            DEFAULT_SHARE_PCT,
        )
    });

    if json {
        let mut payload = serde_json::json!({
            "ready": ordered_ready,
            "blocked": plan.blocked,
            "not_ready": plan.not_ready,
        });
        if let Some(schedule) = shift {
            payload["shift"] = serde_json::to_value(schedule).unwrap_or(serde_json::Value::Null);
        }
        println!("{payload}");
    } else {
        for star in &ordered_ready {
            println!("ready: {} ({})", star.star_id(), star.title);
        }
        if let Some(schedule) = shift {
            println!(
                "shift active={} queued={} deferred={}",
                schedule.active,
                schedule.queued.len(),
                schedule.deferred_non_local.len()
            );
        }
    }

    ExitCode::SUCCESS
}

fn cmd_packet(argv: &[String], json: bool) -> ExitCode {
    if let Err(msg) = validate_subcommand_args(
        argv,
        &["--star", "--code-map", "--window-tokens", "--share-pct"],
    ) {
        return emit_usage_error(&msg, json);
    }
    let Some(star_path) = flag_value(argv, "--star") else {
        return emit_usage_error("missing required flag --star <star.json>", json);
    };
    let code_map_path = flag_value(argv, "--code-map");
    let window_tokens = match parse_usize_flag(argv, "--window-tokens", DEFAULT_WINDOW_TOKENS) {
        Ok(v) => v,
        Err(msg) => return emit_usage_error(&msg, json),
    };
    let share_pct = match parse_u8_flag(argv, "--share-pct", DEFAULT_SHARE_PCT) {
        Ok(v) => v,
        Err(msg) => return emit_usage_error(&msg, json),
    };

    let star: StarSpec = match read_json_file(&star_path) {
        Ok(s) => s,
        Err(e) => return emit_core_error(&e, json),
    };
    let code_map_snippet = match code_map_path {
        Some(path) => match fs::read_to_string(&path) {
            Ok(text) => extract_code_map_snippet(&text, &star.code_map_modules),
            Err(e) => {
                return emit_core_error(
                    &CoreError::Io(format!("failed to read '{path}': {e}")),
                    json,
                );
            }
        },
        None => String::new(),
    };

    let inputs = PacketInputs {
        star: &star,
        code_map_snippet: &code_map_snippet,
        round: 0,
        tries_left: 3,
        last_judgment: None,
        last_handoff: None,
        open_unknowns: &[],
        owner_notes: &[],
        window_tokens,
        budget_share_pct: share_pct,
    };
    let packet = match build_catch_up_packet(&inputs) {
        Ok(p) => p,
        Err(e) => return emit_core_error(&CoreError::Refused(e.to_string()), json),
    };

    if json {
        println!(
            "{}",
            serde_json::json!({
                "budget_bytes": packet.budget_bytes,
                "used_bytes": packet.used_bytes,
                "missing_anchors": packet.missing_anchors,
                "prompt": packet.prompt,
            })
        );
    } else {
        println!("{}", packet.prompt);
    }

    ExitCode::SUCCESS
}

fn cmd_replay(argv: &[String], json: bool) -> ExitCode {
    if let Err(msg) = validate_subcommand_args(argv, &["--fixtures", "--scratch"]) {
        return emit_usage_error(&msg, json);
    }
    let Some(fixtures_path) = flag_value(argv, "--fixtures") else {
        return emit_usage_error("missing required flag --fixtures <fixtures.json>", json);
    };
    let scratch_dir = flag_value(argv, "--scratch")
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("switchboard-replay"));

    let fixtures: Vec<ReplayFixture> = match read_json_file(&fixtures_path) {
        Ok(f) => f,
        Err(e) => return emit_core_error(&e, json),
    };

    let cases = match run_replay_bench(&fixtures, &scratch_dir) {
        Ok(c) => c,
        Err(e) => return emit_core_error(&e, json),
    };
    let all_passed = cases.iter().all(|c| c.passed);

    if json {
        println!(
            "{}",
            serde_json::json!({
                "all_passed": all_passed,
                "cases": cases,
            })
        );
    } else {
        for case in &cases {
            let status = if case.passed { "PASS" } else { "FAIL" };
            println!(
                "{status}: {} (expected {}, got {})",
                case.name, case.expected_outcome, case.actual_outcome
            );
        }
        println!("all_passed={all_passed}");
    }

    if all_passed {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}

fn validate_node_id(id: &str, label: &str) -> Result<(), CoreError> {
    if id.is_empty()
        || !id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        || id.starts_with('-')
        || id.ends_with('-')
    {
        return Err(CoreError::Refused(format!(
            "invalid {label} node id `{id}`: must be lowercase ASCII [a-z0-9-]"
        )));
    }
    Ok(())
}

fn check_sibling_node_fences(
    clone_dir: &Path,
    node_id: &str,
    other_nodes_csv: &str,
    compiled_allowed: &[String],
    compiled_tests: &[String],
) -> Result<(), CoreError> {
    let allowed_set: BTreeSet<&str> = compiled_allowed.iter().map(String::as_str).collect();
    let test_set: BTreeSet<&str> = compiled_tests.iter().map(String::as_str).collect();

    for raw in other_nodes_csv.split(',') {
        let other_id = raw.trim();
        if other_id.is_empty() || other_id == node_id {
            continue;
        }
        validate_node_id(other_id, "sibling")?;
        let path = clone_dir
            .join("roadmap")
            .join("nodes")
            .join(format!("{other_id}.json"));
        let raw_spec = fs::read_to_string(&path)
            .map_err(|e| CoreError::Io(format!("read {}: {e}", path.display())))?;
        let sibling: SpecFile = serde_json::from_str(&raw_spec)
            .map_err(|e| CoreError::Parse(format!("parse {}: {e}", path.display())))?;

        for path_str in &sibling.files_allowed {
            if allowed_set.contains(path_str.as_str()) {
                return Err(CoreError::Refused(format!(
                    "overlapping files_allowed fence `{path_str}` between `{node_id}` and `{other_id}`"
                )));
            }
            if test_set.contains(path_str.as_str()) {
                return Err(CoreError::Refused(format!(
                    "locked test file `{path_str}` in `{node_id}` overlaps files_allowed in `{other_id}`"
                )));
            }
        }
        for path_str in &sibling.test_files {
            if allowed_set.contains(path_str.as_str()) {
                return Err(CoreError::Refused(format!(
                    "files_allowed `{path_str}` in `{node_id}` overlaps locked test_files in `{other_id}`"
                )));
            }
        }
    }
    Ok(())
}

fn cmd_prep(argv: &[String], json: bool) -> ExitCode {
    if let Err(msg) = validate_subcommand_args(
        argv,
        &[
            "--clone",
            "--node",
            "--input",
            "--other-nodes",
            "--window",
            "--share-pct",
        ],
    ) {
        return emit_usage_error(&msg, json);
    }
    let Some(clone_dir) = flag_value(argv, "--clone") else {
        return emit_usage_error("missing required flag --clone <dir>", json);
    };
    let Some(node_id) = flag_value(argv, "--node") else {
        return emit_usage_error("missing required flag --node <id>", json);
    };
    let Some(input_path) = flag_value(argv, "--input") else {
        return emit_usage_error("missing required flag --input <file>", json);
    };
    let other_nodes = flag_value(argv, "--other-nodes");
    let window_tokens = match parse_usize_flag(argv, "--window", DEFAULT_WINDOW_TOKENS) {
        Ok(v) => v,
        Err(msg) => return emit_usage_error(&msg, json),
    };
    let share_pct = match parse_u8_flag(argv, "--share-pct", DEFAULT_SHARE_PCT) {
        Ok(v) => v,
        Err(msg) => return emit_usage_error(&msg, json),
    };

    if let Err(e) = validate_node_id(&node_id, "target") {
        return emit_core_error(&e, json);
    }
    let input: PrepNodeInput = match read_json_file(&input_path) {
        Ok(v) => v,
        Err(e) => return emit_core_error(&e, json),
    };
    let clone_path = PathBuf::from(&clone_dir);
    let node_spec_path = clone_path
        .join("roadmap")
        .join("nodes")
        .join(format!("{node_id}.json"));
    let node_json = match fs::read_to_string(&node_spec_path) {
        Ok(text) => text,
        Err(e) => {
            return emit_core_error(
                &CoreError::Io(format!("read {}: {e}", node_spec_path.display())),
                json,
            );
        }
    };

    let compiled =
        match compile_prep_star_with_window(&input, &node_json, &node_id, window_tokens, share_pct)
        {
            Ok(c) => c,
            Err(e) => return emit_core_error(&e, json),
        };

    if let Some(ref csv) = other_nodes {
        if let Err(e) = check_sibling_node_fences(
            &clone_path,
            &node_id,
            csv,
            &compiled.spec.files_allowed,
            &compiled.spec.locked_test_files,
        ) {
            return emit_core_error(&e, json);
        }
    }

    if json {
        match serde_json::to_string(&compiled) {
            Ok(encoded) => println!("{encoded}"),
            Err(e) => return emit_core_error(&CoreError::Parse(e.to_string()), json),
        }
    } else {
        println!(
            "{}: {:?} ({}/{} bytes, {} allowed, {} checks)",
            compiled.spec.star_id(),
            compiled.readiness.level,
            compiled.readiness.brief_bytes,
            compiled.readiness.size_cap_bytes,
            compiled.spec.files_allowed.len(),
            compiled.spec.checks.len()
        );
    }

    ExitCode::SUCCESS
}

fn cmd_sky_pricing(argv: &[String], json: bool) -> ExitCode {
    if let Err(msg) = validate_subcommand_args(
        argv,
        &["--issues", "--stars", "--code-map", "--pricing", "--window"],
    ) {
        return emit_usage_error(&msg, json);
    }
    let Some(issues_path) = flag_value(argv, "--issues") else {
        return emit_usage_error("missing required flag --issues <file>", json);
    };
    let Some(stars_path) = flag_value(argv, "--stars") else {
        return emit_usage_error("missing required flag --stars <file>", json);
    };
    let code_map_path = flag_value(argv, "--code-map");
    let pricing_path = flag_value(argv, "--pricing");
    let window_tokens = match parse_usize_flag(argv, "--window", DEFAULT_WINDOW_TOKENS) {
        Ok(v) => v,
        Err(msg) => return emit_usage_error(&msg, json),
    };

    let issues: Vec<Issue> = match read_json_file(&issues_path) {
        Ok(v) => v,
        Err(e) => return emit_core_error(&e, json),
    };
    let stars: Vec<StarSpec> = match read_json_file(&stars_path) {
        Ok(v) => v,
        Err(e) => return emit_core_error(&e, json),
    };
    let code_map = match code_map_path {
        Some(path) => match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) => {
                return emit_core_error(
                    &CoreError::Io(format!("failed to read '{path}': {e}")),
                    json,
                );
            }
        },
        None => String::new(),
    };
    let pricing: ChainPricingConfig = match pricing_path {
        Some(path) => match read_json_file(&path) {
            Ok(cfg) => cfg,
            Err(e) => return emit_core_error(&e, json),
        },
        None => ChainPricingConfig::default(),
    };

    let annotations = match annotate_sky_readiness(&issues, &stars, &code_map, window_tokens) {
        Ok(a) => a,
        Err(e) => return emit_core_error(&e, json),
    };
    let chain_cost = match price_longest_chain(&issues, &stars, &code_map, window_tokens, &pricing)
    {
        Ok(c) => c,
        Err(e) => return emit_core_error(&e, json),
    };

    if json {
        println!(
            "{}",
            serde_json::json!({
                "annotations": annotations,
                "chain_cost": chain_cost,
            })
        );
    } else {
        println!(
            "annotations={} chain_len={} qwen_hours={:.2} paid_fallback_usd={:.2} (ready={} cloud_or_split={} missing={})",
            annotations.len(),
            chain_cost.chain_issues.len(),
            chain_cost.total_qwen_hours,
            chain_cost.paid_fallback_usd,
            chain_cost.local_ready_stars,
            chain_cost.cloud_or_split_stars,
            chain_cost.missing_spec_stars
        );
    }

    ExitCode::SUCCESS
}
