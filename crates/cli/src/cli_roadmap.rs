//! `switchboard roadmap <lint | units | wire | drift>`: the CLI faces for `specs/roadmap-run.json`.

use std::collections::{HashMap, HashSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use serde_json::{json, Value};
use switchboard_core::clock::{Clock, SystemClock};
use switchboard_core::error::{CoreError, ErrorBody, ErrorCode};
use switchboard_core::github::queue::Create;
use switchboard_core::github::snapshot::{Issue, RepoSnapshot, SnapshotStore};
use switchboard_core::lock::write_whole;
use switchboard_core::roadmap;
use switchboard_core::roadmap::graph::Size;
use switchboard_core::sky::features::{self, Release};

/// Intercept `switchboard roadmap <lint|units|wire|drift> ...`.
///
/// `argv` is `std::env::args` after skipping the binary name. Returns `None` when the command
/// is not `roadmap` or when `--help`/`--version` is requested so global dispatch handles it.
pub fn command(argv: &[String]) -> Option<ExitCode> {
    if argv.first().map(String::as_str) == Some("help")
        || argv
            .iter()
            .any(|w| matches!(w.as_str(), "--help" | "-h" | "--version" | "-V"))
    {
        return None;
    }
    let mut words: Vec<&str> = Vec::new();
    let mut want_json = false;
    let mut role_missing = false;
    let mut i = 0;
    while i < argv.len() {
        match argv[i].as_str() {
            "--json" => want_json = true,
            "--role" => {
                match argv.get(i + 1) {
                    Some(val) if !val.starts_with("--") => {}
                    _ => role_missing = true,
                }
                i += 2;
                continue;
            }
            w if w.starts_with("--role=") => {
                if w["--role=".len()..].is_empty() {
                    role_missing = true;
                }
            }
            w => words.push(w),
        }
        i += 1;
    }
    if words.first().copied() != Some("roadmap") {
        return None;
    }
    if role_missing {
        return Some(usage_err(want_json, "switchboard: --role needs a value"));
    }
    let rest = &words[1..];
    let Some(sub) = rest.first().copied() else {
        return Some(usage_err(
            want_json,
            "usage: switchboard roadmap <lint|units|wire|drift> ...",
        ));
    };
    let sub_args = &rest[1..];
    Some(match sub {
        "lint" => cmd_lint(sub_args, want_json),
        "units" => cmd_units(sub_args, want_json),
        "wire" => cmd_wire(sub_args, want_json),
        "drift" => cmd_drift(sub_args, want_json),
        other => usage_err(
            want_json,
            &format!(
                "switchboard roadmap: unknown subcommand `{other}` (expected lint, units, wire, or drift)"
            ),
        ),
    })
}

fn check_valued_flags(args: &[&str], valued: &[&str], bool_flags: &[&str]) -> Result<(), String> {
    let mut i = 0;
    while i < args.len() {
        let arg = args[i];
        if valued.contains(&arg) {
            let Some(val) = args.get(i + 1) else {
                return Err(format!("missing value for `{arg}`"));
            };
            if val.starts_with("--") {
                return Err(format!("missing value for `{arg}` (got `{val}`)"));
            }
            i += 2;
            continue;
        }
        if bool_flags.contains(&arg) {
            i += 1;
            continue;
        }
        if arg.starts_with('-') {
            return Err(format!("unknown flag `{arg}`"));
        }
        i += 1;
    }
    Ok(())
}

fn cmd_lint(args: &[&str], want_json: bool) -> ExitCode {
    if let Err(msg) = check_valued_flags(args, &[], &[]) {
        return usage_err(want_json, &format!("switchboard roadmap lint: {msg}"));
    }
    let [clone] = args else {
        return usage_err(
            want_json,
            "usage: switchboard roadmap lint <clone> [--json]",
        );
    };

    let report = match roadmap::lint(Path::new(clone)) {
        Ok(report) => report,
        Err(err) => return core_err(want_json, &err),
    };

    if want_json {
        let errors: Vec<Value> = report
            .errors
            .iter()
            .map(|f| json!({ "check": f.check, "id": f.id, "message": f.message }))
            .collect();
        let warnings: Vec<Value> = report
            .warnings
            .iter()
            .map(|f| json!({ "check": f.check, "id": f.id, "message": f.message }))
            .collect();
        print_json(&json!({
            "ok": report.ok(),
            "nodes": report.nodes,
            "unspecified": report.unspecified,
            "errors": errors,
            "warnings": warnings,
        }));
    } else {
        println!(
            "roadmap: {} nodes, {} unspecified",
            report.nodes, report.unspecified
        );
        let safe = |s: &str| -> String {
            s.chars()
                .flat_map(|c| {
                    if c.is_control() {
                        c.escape_default().collect::<Vec<_>>()
                    } else {
                        vec![c]
                    }
                })
                .collect()
        };
        for f in &report.errors {
            println!("error {} [{}]: {}", safe(&f.id), f.check, safe(&f.message));
        }
        for f in &report.warnings {
            println!(
                "warning {} [{}]: {}",
                safe(&f.id),
                f.check,
                safe(&f.message)
            );
        }
    }

    if report.ok() {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}

fn cmd_units(args: &[&str], want_json: bool) -> ExitCode {
    if let Err(msg) = check_valued_flags(args, &["--repo", "--out"], &[]) {
        return usage_err(want_json, &format!("switchboard roadmap units: {msg}"));
    }
    let mut clone: Option<&str> = None;
    let mut repo_opt: Option<&str> = None;
    let mut out_opt: Option<&str> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i] {
            "--repo" => {
                repo_opt = args.get(i + 1).copied();
                i += 2;
                continue;
            }
            "--out" => {
                out_opt = args.get(i + 1).copied();
                i += 2;
                continue;
            }
            pos => {
                if clone.is_some() {
                    return usage_err(
                        want_json,
                        "switchboard roadmap units: unexpected extra argument",
                    );
                }
                clone = Some(pos);
            }
        }
        i += 1;
    }

    let Some(clone_str) = clone else {
        return usage_err(
            want_json,
            "usage: switchboard roadmap units <clone> [--repo <owner/name>] [--out <batch_file>] [--json]",
        );
    };
    let clone_path = PathBuf::from(clone_str);
    let md = match read_roadmap(&clone_path) {
        Ok(text) => text,
        Err(err) => return core_err(want_json, &err),
    };
    let graph = match roadmap::graph::parse(&md) {
        Ok(g) => g,
        Err(err) => return core_err(want_json, &err),
    };
    let feat_block = match features::parse(&md) {
        Ok(f) => f,
        Err(err) => return core_err(want_json, &err),
    };

    let node_sizes: HashMap<&str, &'static str> = graph
        .nodes
        .iter()
        .map(|n| {
            let s = match n.size {
                Size::Easy => "easy",
                Size::Medium => "medium",
                Size::Hard => "hard",
            };
            (n.id.as_str(), s)
        })
        .collect();
    let feature_milestones: HashMap<&str, &'static str> = feat_block
        .features
        .iter()
        .map(|f| {
            let ms = match f.release {
                Release::V1 => "1.0",
                Release::After1 => "After 1.0",
                Release::After2 => "After 2.0",
            };
            (f.id.as_str(), ms)
        })
        .collect();

    for node in &graph.nodes {
        if !feature_milestones.contains_key(node.feature.as_str()) {
            return core_err(
                want_json,
                &CoreError::Refused(format!(
                    "unknown feature `{}` on node `{}`",
                    node.feature, node.id
                )),
            );
        }
    }
    let (repo, issues) = resolve_repo_and_issues(&clone_path, repo_opt);
    let planned = roadmap::units::plan(&graph, &issues, &repo);

    let enriched: Vec<Create> = planned
        .into_iter()
        .map(|item| match item {
            Create::Issue {
                repo,
                title,
                body,
                mut labels,
                mut milestone,
            } => {
                let node_id = label_value(&labels, "node:");
                let feature_id = label_value(&labels, "feature:");
                if !labels.iter().any(|l| l.starts_with("size:")) {
                    let size = node_id
                        .as_deref()
                        .and_then(|id| node_sizes.get(id).copied())
                        .unwrap_or("medium");
                    labels.push(format!("size:{size}"));
                }
                if milestone.is_none() {
                    let ms = feature_id
                        .as_deref()
                        .and_then(|fid| feature_milestones.get(fid).copied())
                        .unwrap_or("1.0");
                    milestone = Some(ms.to_string());
                }
                Create::Issue {
                    repo,
                    title,
                    body,
                    labels,
                    milestone,
                }
            }
            other => other,
        })
        .collect();

    if let Some(out_path) = out_opt {
        let target = Path::new(out_path);
        if let Some(parent) = target.parent().filter(|p| !p.as_os_str().is_empty()) {
            if let Err(err) = fs::create_dir_all(parent) {
                return core_err(
                    want_json,
                    &CoreError::Io(format!("{}: {err}", parent.display())),
                );
            }
        }
        let mut encoded = match serde_json::to_vec_pretty(&enriched) {
            Ok(bytes) => bytes,
            Err(err) => {
                return core_err(
                    want_json,
                    &CoreError::Parse(format!("serialize units batch: {err}")),
                );
            }
        };
        encoded.push(b'\n');
        if let Err(err) = write_whole(target, &encoded) {
            return core_err(want_json, &err);
        }
    }

    if want_json {
        print_json(&json!({
            "repo": repo,
            "to_create": enriched.len(),
            "items": enriched,
            "out": out_opt,
        }));
    } else {
        println!("{repo}: {} unit(s) to create", enriched.len());
        if let Some(out_path) = out_opt {
            println!("wrote {out_path}");
        }
    }
    ExitCode::SUCCESS
}

fn cmd_wire(args: &[&str], want_json: bool) -> ExitCode {
    if let Err(msg) = check_valued_flags(args, &["--clone"], &[]) {
        return usage_err(want_json, &format!("switchboard roadmap wire: {msg}"));
    }
    let mut repo_arg: Option<&str> = None;
    let mut clone_opt: Option<&str> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i] {
            "--clone" => {
                clone_opt = args.get(i + 1).copied();
                i += 2;
                continue;
            }
            pos => {
                if repo_arg.is_some() {
                    return usage_err(
                        want_json,
                        "switchboard roadmap wire: unexpected extra argument",
                    );
                }
                repo_arg = Some(pos);
            }
        }
        i += 1;
    }

    let Some(repo_arg) = repo_arg else {
        return usage_err(
            want_json,
            "usage: switchboard roadmap wire <repo> [--clone <path>] [--json]",
        );
    };

    let data = data_dir();
    let snap = match load_snapshot(&data, repo_arg) {
        Ok(s) => s,
        Err(err) => return not_found_or_core_err(want_json, &err),
    };
    let clone_path = resolve_clone_path(&snap.repo, clone_opt);
    let md = match read_roadmap(&clone_path) {
        Ok(text) => text,
        Err(err) => return core_err(want_json, &err),
    };
    let graph = match roadmap::graph::parse(&md) {
        Ok(g) => g,
        Err(err) => return core_err(want_json, &err),
    };

    let mut numbers: HashMap<String, u64> = HashMap::new();
    for issue in &snap.issues {
        if let Some(node_id) = label_value(&issue.labels, "node:") {
            numbers.insert(node_id, issue.number);
        }
    }

    let existing_links = match load_existing_links(&data, &snap.repo, &snap.issues) {
        Ok(links) => links,
        Err(err) => return core_err(want_json, &err),
    };
    let desired_links = match roadmap::units::wire(&graph, &numbers, &[]) {
        Ok(links) => links,
        Err(err) => return core_err(want_json, &err),
    };
    let desired_set: HashSet<(u64, u64)> = desired_links
        .iter()
        .map(|l| (l.blocked, l.blocker))
        .collect();
    let extra_links = existing_links
        .iter()
        .filter(|pair| !desired_set.contains(pair))
        .count();

    let missing = match roadmap::units::wire(&graph, &numbers, &existing_links) {
        Ok(links) => links,
        Err(err) => return core_err(want_json, &err),
    };
    let links_json: Vec<Value> = missing
        .iter()
        .map(|l| json!({ "blocked": l.blocked, "blocker": l.blocker }))
        .collect();

    if want_json {
        print_json(&json!({
            "repo": snap.repo,
            "missing_links": missing.len(),
            "extra_links": extra_links,
            "links": links_json,
        }));
    } else {
        println!(
            "{}: {} missing link(s), {} extra link(s)",
            snap.repo,
            missing.len(),
            extra_links
        );
        for l in &missing {
            println!("link #{} blocked by #{}", l.blocked, l.blocker);
        }
    }
    ExitCode::SUCCESS
}

fn cmd_drift(args: &[&str], want_json: bool) -> ExitCode {
    if let Err(msg) = check_valued_flags(args, &["--clone", "--today"], &[]) {
        return usage_err(want_json, &format!("switchboard roadmap drift: {msg}"));
    }
    let mut repo_arg: Option<&str> = None;
    let mut clone_opt: Option<&str> = None;
    let mut today_opt: Option<&str> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i] {
            "--clone" => {
                clone_opt = args.get(i + 1).copied();
                i += 2;
                continue;
            }
            "--today" => {
                today_opt = args.get(i + 1).copied();
                i += 2;
                continue;
            }
            pos => {
                if repo_arg.is_some() {
                    return usage_err(
                        want_json,
                        "switchboard roadmap drift: unexpected extra argument",
                    );
                }
                repo_arg = Some(pos);
            }
        }
        i += 1;
    }

    let Some(repo_arg) = repo_arg else {
        return usage_err(
            want_json,
            "usage: switchboard roadmap drift <repo> [--clone <path>] [--today <YYYY-MM-DD>] [--json]",
        );
    };

    let data = data_dir();
    let snap = match load_snapshot(&data, repo_arg) {
        Ok(s) => s,
        Err(err) => return not_found_or_core_err(want_json, &err),
    };
    let clone_path = resolve_clone_path(&snap.repo, clone_opt);
    let md = match read_roadmap(&clone_path) {
        Ok(text) => text,
        Err(err) => return core_err(want_json, &err),
    };
    let today = today_opt
        .map(str::to_string)
        .unwrap_or_else(|| format_utc_date(SystemClock.now()));
    let items = match roadmap::drift::find(&md, &snap.issues, &today) {
        Ok(items) => items,
        Err(err) => return core_err(want_json, &err),
    };

    if want_json {
        print_json(&json!({
            "repo": snap.repo,
            "items": items,
        }));
    } else {
        println!("{}: {} drift item(s)", snap.repo, items.len());
        for item in &items {
            println!("{:?} [{}]: {}", item.kind, item.reference, item.message);
        }
    }
    ExitCode::SUCCESS
}

fn read_roadmap(clone_path: &Path) -> Result<String, CoreError> {
    let path = clone_path.join("ROADMAP.md");
    fs::read_to_string(&path).map_err(|err| CoreError::Io(format!("{}: {err}", path.display())))
}

fn resolve_repo_and_issues(clone_path: &Path, repo_opt: Option<&str>) -> (String, Vec<Issue>) {
    let store = SnapshotStore::new(&data_dir());
    if let Some(repo) = repo_opt {
        if let Ok(Some(snap)) = store.load(repo) {
            return (snap.repo, snap.issues);
        }
        if let Ok(all) = store.load_all() {
            if let Some(snap) = all.into_iter().find(|s| repo_matches(&s.repo, repo)) {
                return (snap.repo, snap.issues);
            }
        }
        return (repo.to_string(), Vec::new());
    }
    if let Ok(all) = store.load_all() {
        if all.len() == 1 {
            let snap = all.into_iter().next().expect("len == 1");
            return (snap.repo, snap.issues);
        }
    }
    let abs = clone_path
        .canonicalize()
        .unwrap_or_else(|_| env::current_dir().unwrap_or_default().join(clone_path));
    let fallback = abs
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("repo")
        .to_string();
    (fallback, Vec::new())
}

fn load_snapshot(data: &Path, repo_arg: &str) -> Result<RepoSnapshot, CoreError> {
    let store = SnapshotStore::new(data);
    if let Some(snap) = store.load(repo_arg)? {
        return Ok(snap);
    }
    let all = store.load_all()?;
    all.into_iter()
        .find(|s| repo_matches(&s.repo, repo_arg))
        .ok_or_else(|| CoreError::Refused(format!("no snapshot found for repo `{repo_arg}`")))
}

fn repo_matches(full: &str, query: &str) -> bool {
    full == query || full.rsplit('/').next() == Some(query)
}

fn resolve_clone_path(full_repo: &str, clone_opt: Option<&str>) -> PathBuf {
    if let Some(c) = clone_opt {
        return PathBuf::from(c);
    }
    let name = full_repo.rsplit('/').next().unwrap_or(full_repo);
    dev_root().join(name)
}

fn load_existing_links(
    data: &Path,
    full_repo: &str,
    issues: &[Issue],
) -> Result<Vec<(u64, u64)>, CoreError> {
    let key = full_repo.replace('/', "__");
    let link_file = data.join("links").join(format!("{key}.json"));
    if link_file.is_file() {
        let raw = fs::read_to_string(&link_file)
            .map_err(|err| CoreError::Io(format!("{}: {err}", link_file.display())))?;
        let parsed: Vec<(u64, u64)> = serde_json::from_str(&raw)
            .map_err(|err| CoreError::Parse(format!("{}: {err}", link_file.display())))?;
        return Ok(parsed);
    }
    Ok(parse_blocked_by_from_bodies(issues))
}

pub(crate) fn parse_blocked_by_from_bodies(issues: &[Issue]) -> Vec<(u64, u64)> {
    let mut pairs = Vec::new();
    for issue in issues {
        for line in issue.body.lines() {
            let trimmed = line.trim();
            let lower = trimmed.to_ascii_lowercase();
            let rest = if let Some(r) = lower.strip_prefix("blocked by") {
                &trimmed[trimmed.len() - r.len()..]
            } else if let Some(r) = lower.strip_prefix("blocked_by") {
                &trimmed[trimmed.len() - r.len()..]
            } else {
                continue;
            };
            for token in rest.split(|c: char| !c.is_ascii_digit()) {
                if token.is_empty() {
                    continue;
                }
                if let Ok(blocker) = token.parse::<u64>() {
                    if blocker > 0 && blocker != issue.number {
                        let pair = (issue.number, blocker);
                        if !pairs.contains(&pair) {
                            pairs.push(pair);
                        }
                    }
                }
            }
        }
    }
    pairs
}

pub(crate) fn label_value(labels: &[String], prefix: &str) -> Option<String> {
    labels
        .iter()
        .find_map(|l| l.strip_prefix(prefix).map(str::to_string))
}

pub(crate) fn data_dir() -> PathBuf {
    if let Some(v) = env::var_os("SWITCHBOARD_DATA").filter(|v| !v.is_empty()) {
        return PathBuf::from(v);
    }
    #[cfg(target_os = "windows")]
    {
        if let Some(local) = env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty()) {
            return PathBuf::from(local).join("app.switchboard.desktop");
        }
        if let Some(app) = env::var_os("APPDATA").filter(|v| !v.is_empty()) {
            return PathBuf::from(app).join("app.switchboard.desktop");
        }
    }
    #[cfg(target_os = "macos")]
    {
        if let Some(home) = env::var_os("HOME").filter(|v| !v.is_empty()) {
            return PathBuf::from(home)
                .join("Library")
                .join("Application Support")
                .join("app.switchboard.desktop");
        }
    }
    if let Some(xdg) = env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()) {
        return PathBuf::from(xdg).join("app.switchboard.desktop");
    }
    if let Some(home) = env::var_os("HOME").filter(|v| !v.is_empty()) {
        return PathBuf::from(home)
            .join(".local")
            .join("share")
            .join("app.switchboard.desktop");
    }
    PathBuf::from("app.switchboard.desktop")
}

pub(crate) fn dev_root() -> PathBuf {
    if let Some(v) = env::var_os("SWITCHBOARD_DEV_ROOT").filter(|v| !v.is_empty()) {
        return PathBuf::from(v);
    }
    #[cfg(target_os = "windows")]
    {
        PathBuf::from(r"D:\dev")
    }
    #[cfg(not(target_os = "windows"))]
    {
        if let Some(home) = env::var_os("HOME").filter(|v| !v.is_empty()) {
            PathBuf::from(home).join("dev")
        } else {
            PathBuf::from("dev")
        }
    }
}

pub(crate) fn format_utc_date(secs: i64) -> String {
    let days = secs.div_euclid(86_400);
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    format!("{year:04}-{m:02}-{d:02}")
}

fn print_json(value: &Value) {
    if let Ok(text) = serde_json::to_string_pretty(value) {
        println!("{text}");
    }
}

fn usage_err(want_json: bool, message: &str) -> ExitCode {
    if want_json {
        let body = ErrorBody::new(ErrorCode::Usage, message);
        print_json(&json!({ "error": body }));
    }
    eprintln!("{message}");
    ExitCode::from(2)
}

fn not_found_or_core_err(want_json: bool, err: &CoreError) -> ExitCode {
    if let CoreError::Refused(msg) = err {
        if msg.starts_with("no snapshot found") {
            let body = ErrorBody::new(ErrorCode::NotFound, msg.clone());
            if want_json {
                print_json(&json!({ "error": body }));
            }
            eprintln!("{msg}");
            return ExitCode::from(1);
        }
    }
    core_err(want_json, err)
}

fn core_err(want_json: bool, err: &CoreError) -> ExitCode {
    let body = ErrorBody::from(err);
    if want_json {
        print_json(&json!({ "error": body }));
    }
    eprintln!("{}", body.message);
    ExitCode::from(1)
}
