//! `switchboard bug <scan | capture | validate | owner | dedupe | record | archive | next | job | attempts | lesson-check | signature-check | status-row | sweep>` (Wave 26).

use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use switchboard_core::bug::fix::{
    self, GitGrep, LessonError, Refusal, Repro, Request, ShellMain, SignatureError, StatusRow,
    NOT_NOW_EXIT,
};
use switchboard_core::bug::intake::{self, Report};
use switchboard_core::bug::sweep::{self, Search};
use switchboard_core::bug::{parse_owners, Bug, OwnerRow};
use switchboard_core::clock::{Clock, SystemClock};
use switchboard_core::error::{CoreError, ErrorBody, ErrorCode};
use switchboard_core::github::snapshot::SnapshotStore;
use switchboard_core::line_file;
use switchboard_core::lock::{write_whole, FileLock};
use switchboard_core::runner::spec;
use switchboard_core::runner::waiting::RunnerItems;

use super::cli_roadmap::{data_dir, dev_root, format_utc_date};
use super::cli_unit::{claim_store, parse_two_dot_range, resolve_state_remote};

const VALUED_FLAGS: &[&str] = &[
    "--inbox",
    "--raw-root",
    "--date",
    "--owners",
    "--issue",
    "--repo",
    "--raw-copy",
    "--archive-root",
    "--machine",
    "--state-remote",
    "--lane",
    "--out",
    "--clone",
    "--scope",
    "--repro-test",
    "--repro-cmd",
    "--diff-file",
    "--spec",
    "--range",
    "--bug",
    "--test",
    "--base",
    "--head",
    "--patterns",
    "--class-id",
    "--branch",
    "--area",
    "--siblings",
];

const BOOL_FLAGS: &[&str] = &["--link", "--write"];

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
    if words.first().copied() != Some("bug") {
        return None;
    }
    if role_missing {
        return Some(usage_err(want_json, "switchboard: --role needs a value"));
    }
    let rest = &words[1..];
    let Some(sub) = rest.first().copied() else {
        return Some(usage_err(
            want_json,
            "usage: switchboard bug <scan|capture|validate|owner|dedupe|record|archive|next|job|attempts|lesson-check|signature-check|status-row|sweep> ...",
        ));
    };
    let sub_args = &rest[1..];
    if let Err(msg) = check_valued_flags(sub_args) {
        return Some(usage_err(
            want_json,
            &format!("switchboard bug {sub}: {msg}"),
        ));
    }
    Some(match sub {
        "scan" => cmd_scan(sub_args, want_json),
        "capture" => cmd_capture(sub_args, want_json),
        "validate" => cmd_validate(sub_args, want_json),
        "owner" => cmd_owner(sub_args, want_json),
        "dedupe" => cmd_dedupe(sub_args, want_json),
        "record" => cmd_record(sub_args, want_json),
        "archive" => cmd_archive(sub_args, want_json),
        "next" => cmd_next(sub_args, want_json),
        "job" => cmd_job(sub_args, want_json),
        "attempts" => cmd_attempts(sub_args, want_json),
        "lesson-check" => cmd_lesson_check(sub_args, want_json),
        "signature-check" => cmd_signature_check(sub_args, want_json),
        "status-row" => cmd_status_row(sub_args, want_json),
        "sweep" => cmd_sweep(sub_args, want_json),
        other => usage_err(
            want_json,
            &format!("switchboard bug: unknown subcommand `{other}`"),
        ),
    })
}

fn check_valued_flags(args: &[&str]) -> Result<(), String> {
    let mut i = 0;
    while i < args.len() {
        let arg = args[i];
        if arg == "--" {
            break;
        }
        if VALUED_FLAGS.contains(&arg) {
            let Some(next) = args.get(i + 1).copied() else {
                return Err(format!("flag `{arg}` requires a value"));
            };
            if next.starts_with("--") {
                return Err(format!("flag `{arg}` requires a value, got `{next}`"));
            }
            i += 2;
            continue;
        }
        if BOOL_FLAGS.contains(&arg) {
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

fn flag_value<'a>(args: &'a [&'a str], name: &str) -> Option<&'a str> {
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--" {
            break;
        }
        if args[i] == name {
            return args.get(i + 1).copied();
        }
        if VALUED_FLAGS.contains(&args[i]) {
            i += 2;
            continue;
        }
        i += 1;
    }
    None
}

fn flag_values<'a>(args: &'a [&'a str], name: &str) -> Vec<&'a str> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--" {
            break;
        }
        if args[i] == name {
            if let Some(val) = args.get(i + 1).copied() {
                out.push(val);
            }
            i += 2;
            continue;
        }
        if VALUED_FLAGS.contains(&args[i]) {
            i += 2;
            continue;
        }
        i += 1;
    }
    out
}

fn has_flag(args: &[&str], name: &str) -> bool {
    for &a in args {
        if a == "--" {
            break;
        }
        if a == name {
            return true;
        }
    }
    false
}

fn positional<'a>(args: &'a [&'a str]) -> Vec<&'a str> {
    let mut out = Vec::new();
    let mut i = 0;
    let mut after_sep = false;
    while i < args.len() {
        let a = args[i];
        if !after_sep && a == "--" {
            after_sep = true;
            i += 1;
            continue;
        }
        if !after_sep && VALUED_FLAGS.contains(&a) {
            i += 2;
            continue;
        }
        if !after_sep && BOOL_FLAGS.contains(&a) {
            i += 1;
            continue;
        }
        out.push(a);
        i += 1;
    }
    out
}

struct BugPaths {
    data: PathBuf,
    ledger: PathBuf,
    inbox: PathBuf,
    raw_root: PathBuf,
    reports_dir: PathBuf,
    owners_file: PathBuf,
    classes_file: PathBuf,
}

impl BugPaths {
    fn from_env() -> Self {
        let data = data_dir();
        let pipe = env::var_os("SWITCHBOARD_PIPELINE")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        let ledger = env::var_os("SWITCHBOARD_BUG_LEDGER")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| data.join("bugs.jsonl"));
        let inbox = env::var_os("SWITCHBOARD_BUG_DROP")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| data.join("Bugs"));
        let raw_root = env::var_os("SWITCHBOARD_BUG_RAW")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| data.join("bug-raw"));
        let reports_dir = env::var_os("SWITCHBOARD_BUG_REPORTS")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| data.join("bug-reports"));
        let owners_file = env::var_os("SWITCHBOARD_BUG_OWNERS")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| pipe.join("config").join("bug-owners.json"));
        let classes_file = env::var_os("SWITCHBOARD_BUG_CLASSES")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| data.join("bug-classes.json"));
        Self {
            data,
            ledger,
            inbox,
            raw_root,
            reports_dir,
            owners_file,
            classes_file,
        }
    }
}

fn load_private_words() -> Vec<String> {
    if let Ok(raw) = env::var("SWITCHBOARD_PRIVATE_WORDS") {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            let as_path = Path::new(trimmed);
            if as_path.is_file() {
                if let Ok(text) = fs::read_to_string(as_path) {
                    return text
                        .lines()
                        .map(str::trim)
                        .filter(|l| !l.is_empty())
                        .map(str::to_string)
                        .collect();
                }
            }
            return trimmed
                .split(',')
                .map(str::trim)
                .filter(|w| !w.is_empty())
                .map(str::to_string)
                .collect();
        }
    }
    let pipe = env::var_os("SWITCHBOARD_PIPELINE")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    let candidate = pipe.join("config").join("private-words.txt");
    if let Ok(text) = fs::read_to_string(candidate) {
        return text
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(str::to_string)
            .collect();
    }
    Vec::new()
}

fn read_report_text(paths: &BugPaths, id_or_file: &str) -> Result<String, CoreError> {
    let direct = Path::new(id_or_file);
    if direct.is_file() {
        return fs::read_to_string(direct)
            .map_err(|e| CoreError::Io(format!("{}: {e}", direct.display())));
    }
    let name = id_or_file.strip_suffix(".json").unwrap_or(id_or_file);
    let candidate = paths.reports_dir.join(format!("{name}.json"));
    fs::read_to_string(&candidate)
        .map_err(|e| CoreError::Io(format!("{}: {e}", candidate.display())))
}

fn load_owners(paths: &BugPaths, override_file: Option<&str>) -> Result<Vec<OwnerRow>, CoreError> {
    let path = override_file
        .map(PathBuf::from)
        .unwrap_or_else(|| paths.owners_file.clone());
    let text =
        fs::read_to_string(&path).map_err(|e| CoreError::Io(format!("{}: {e}", path.display())))?;
    parse_owners(&text)
}

fn bug_slug(id: &str) -> String {
    id.chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct StoredRepro {
    test: String,
    cmd: String,
}

fn repro_sidecar_path(data: &Path, bug_id: &str) -> PathBuf {
    data.join("bug-repros")
        .join(format!("{}.json", bug_slug(bug_id)))
}

fn load_repro_sidecar(data: &Path, bug_id: &str) -> Option<StoredRepro> {
    let path = repro_sidecar_path(data, bug_id);
    let raw = fs::read_to_string(path).ok()?;
    serde_json::from_str(&raw).ok()
}

// ---- subcommands -------------------------------------------------------------------------

fn cmd_scan(args: &[&str], want_json: bool) -> ExitCode {
    if !positional(args).is_empty() {
        return usage_err(
            want_json,
            "usage: switchboard bug scan [--inbox <dir>] [--json]",
        );
    }
    let paths = BugPaths::from_env();
    let inbox = flag_value(args, "--inbox")
        .map(PathBuf::from)
        .unwrap_or_else(|| paths.inbox.clone());
    let bugs = match intake::read_bugs(&paths.ledger) {
        Ok(b) => b,
        Err(e) => return core_err(want_json, &e),
    };
    let found = if inbox.is_dir() {
        match intake::scan(&inbox, &bugs) {
            Ok(f) => f,
            Err(e) => return core_err(want_json, &e),
        }
    } else {
        Vec::new()
    };

    let mut reports: Vec<Value> = found
        .iter()
        .map(|f| json!({ "id": f.id, "path": f.path, "source": "drop" }))
        .collect();

    if let Ok(snaps) = SnapshotStore::new(&paths.data).load_all() {
        for snap in snaps {
            for issue in snap.issues {
                if issue.state.eq_ignore_ascii_case("open")
                    && issue.labels.iter().any(|l| l == "bug")
                    && !bugs
                        .iter()
                        .any(|b| b.repo == snap.repo && b.issue == issue.number)
                {
                    reports.push(json!({
                        "id": format!("{}#{}", snap.repo, issue.number),
                        "repo": snap.repo,
                        "issue": issue.number,
                        "source": "issue",
                    }));
                }
            }
        }
    }

    if want_json {
        print_json(&json!({ "reports": reports }));
    } else {
        println!("{} bug report(s) waiting", reports.len());
    }

    if reports.is_empty() {
        ExitCode::from(NOT_NOW_EXIT as u8)
    } else {
        ExitCode::SUCCESS
    }
}

fn cmd_capture(args: &[&str], want_json: bool) -> ExitCode {
    let pos = positional(args);
    let [id_or_path] = pos.as_slice() else {
        return usage_err(
            want_json,
            "usage: switchboard bug capture <report_id_or_path> [--inbox <dir>] [--raw-root <dir>] [--date <YYYY-MM-DD>] [--json]",
        );
    };
    let paths = BugPaths::from_env();
    let inbox = flag_value(args, "--inbox")
        .map(PathBuf::from)
        .unwrap_or_else(|| paths.inbox.clone());
    let raw_root = flag_value(args, "--raw-root")
        .map(PathBuf::from)
        .unwrap_or_else(|| paths.raw_root.clone());
    let date = flag_value(args, "--date")
        .map(str::to_string)
        .unwrap_or_else(|| format_utc_date(SystemClock.now()));

    let orig = if Path::new(id_or_path).is_file() {
        PathBuf::from(id_or_path)
    } else {
        let found = match intake::scan(&inbox, &[]) {
            Ok(f) => f,
            Err(e) => return core_err(want_json, &e),
        };
        let Some(hit) = found.into_iter().find(|f| f.id == *id_or_path) else {
            return code_err(
                want_json,
                ErrorCode::NotFound,
                &format!("no zip in `{}` with id `{id_or_path}`", inbox.display()),
                1,
            );
        };
        hit.path
    };

    let bytes = match fs::read(&orig) {
        Ok(b) => b,
        Err(e) => {
            return core_err(
                want_json,
                &CoreError::Io(format!("{}: {e}", orig.display())),
            )
        }
    };
    let id = intake::sha256_hex(&bytes);
    let raw_dir = match intake::capture(&orig, &raw_root, &date) {
        Ok(d) => d,
        Err(e) => return core_err(want_json, &e),
    };

    if want_json {
        print_json(&json!({
            "id": id,
            "raw_copy": raw_dir,
        }));
    } else {
        println!("{}", raw_dir.display());
    }
    ExitCode::SUCCESS
}

fn cmd_validate(args: &[&str], want_json: bool) -> ExitCode {
    let pos = positional(args);
    let [id_or_file] = pos.as_slice() else {
        return usage_err(
            want_json,
            "usage: switchboard bug validate <report_id_or_file> [--json]",
        );
    };
    let paths = BugPaths::from_env();
    let text = match read_report_text(&paths, id_or_file) {
        Ok(t) => t,
        Err(e) => return core_err(want_json, &e),
    };
    let private_words = load_private_words();
    let report = match intake::validate(&text, &private_words) {
        Ok(r) => r,
        Err(e) => return core_err(want_json, &e),
    };

    if want_json {
        if let Ok(v) = serde_json::to_value(&report) {
            print_json(&v);
        }
    } else {
        println!("{} ({})", report.id, report.report_class);
    }
    ExitCode::SUCCESS
}

fn cmd_owner(args: &[&str], want_json: bool) -> ExitCode {
    let pos = positional(args);
    let [id_or_file] = pos.as_slice() else {
        return usage_err(
            want_json,
            "usage: switchboard bug owner <report_id_or_file> [--owners <file>] [--json]",
        );
    };
    let paths = BugPaths::from_env();
    let text = match read_report_text(&paths, id_or_file) {
        Ok(t) => t,
        Err(e) => return core_err(want_json, &e),
    };
    let report: Report = match intake::validate(&text, &load_private_words()) {
        Ok(r) => r,
        Err(e) => return core_err(want_json, &e),
    };
    let owners = match load_owners(&paths, flag_value(args, "--owners")) {
        Ok(o) => o,
        Err(e) => return core_err(want_json, &e),
    };
    let row = match intake::owner(&owners, &report.app) {
        Ok(r) => r,
        Err(e) => return core_err(want_json, &e),
    };

    if want_json {
        if let Ok(v) = serde_json::to_value(row) {
            print_json(&v);
        }
    } else {
        println!("{}", row.repo);
    }
    ExitCode::SUCCESS
}

fn cmd_dedupe(args: &[&str], want_json: bool) -> ExitCode {
    let pos = positional(args);
    let [id_or_file] = pos.as_slice() else {
        return usage_err(
            want_json,
            "usage: switchboard bug dedupe <report_id_or_file> [--owners <file>] [--link] [--json]",
        );
    };
    let paths = BugPaths::from_env();
    let text = match read_report_text(&paths, id_or_file) {
        Ok(t) => t,
        Err(e) => return core_err(want_json, &e),
    };
    let report = match intake::validate(&text, &load_private_words()) {
        Ok(r) => r,
        Err(e) => return core_err(want_json, &e),
    };
    let owners = match load_owners(&paths, flag_value(args, "--owners")) {
        Ok(o) => o,
        Err(e) => return core_err(want_json, &e),
    };
    let owner = match intake::owner(&owners, &report.app) {
        Ok(r) => r,
        Err(e) => return core_err(want_json, &e),
    };
    let bugs = match intake::read_bugs(&paths.ledger) {
        Ok(b) => b,
        Err(e) => return core_err(want_json, &e),
    };
    let matched = intake::dedupe(&bugs, &owner.repo, report.error_signature.as_deref()).cloned();
    if has_flag(args, "--link") {
        if let Some(ref m) = matched {
            if let Err(e) = intake::link_duplicate(&paths.ledger, &m.id, &report.id) {
                return core_err(want_json, &e);
            }
        }
    }

    if want_json {
        print_json(&json!({
            "match": matched.as_ref().map(|b| b.id.clone()),
            "bug": matched,
        }));
    } else if let Some(m) = matched {
        println!("duplicate of {}", m.id);
    } else {
        println!("unique");
    }
    ExitCode::SUCCESS
}

fn cmd_record(args: &[&str], want_json: bool) -> ExitCode {
    let pos = positional(args);
    let [id_or_file] = pos.as_slice() else {
        return usage_err(
            want_json,
            "usage: switchboard bug record <report_id_or_file> --issue <n> [--repo <owner/name>] [--owners <file>] [--json]",
        );
    };
    let Some(issue_raw) = flag_value(args, "--issue") else {
        return usage_err(want_json, "switchboard bug record: `--issue` is required");
    };
    let Ok(issue) = issue_raw.parse::<u64>() else {
        return usage_err(
            want_json,
            &format!("switchboard bug record: invalid `--issue` `{issue_raw}`"),
        );
    };
    if issue == 0 {
        return usage_err(
            want_json,
            "switchboard bug record: `--issue` must be a positive integer",
        );
    }

    let paths = BugPaths::from_env();
    let text = match read_report_text(&paths, id_or_file) {
        Ok(t) => t,
        Err(e) => return core_err(want_json, &e),
    };
    let report = match intake::validate(&text, &load_private_words()) {
        Ok(r) => r,
        Err(e) => return core_err(want_json, &e),
    };
    let repo = match flag_value(args, "--repo") {
        Some(r) => r.to_string(),
        None => {
            let owners = match load_owners(&paths, flag_value(args, "--owners")) {
                Ok(o) => o,
                Err(e) => return core_err(want_json, &e),
            };
            match intake::owner(&owners, &report.app) {
                Ok(r) => r.repo.clone(),
                Err(e) => return core_err(want_json, &e),
            }
        }
    };
    if let Some(parent) = paths.ledger.parent().filter(|p| !p.as_os_str().is_empty()) {
        if let Err(e) = fs::create_dir_all(parent) {
            return core_err(
                want_json,
                &CoreError::Io(format!("{}: {e}", parent.display())),
            );
        }
    }
    let bug = match intake::record(&paths.ledger, &report, &repo, issue) {
        Ok(b) => b,
        Err(e) => return core_err(want_json, &e),
    };

    if want_json {
        if let Ok(v) = serde_json::to_value(&bug) {
            print_json(&v);
        }
    } else {
        println!("recorded {}", bug.id);
    }
    ExitCode::SUCCESS
}

fn cmd_archive(args: &[&str], want_json: bool) -> ExitCode {
    let pos = positional(args);
    let [id_or_path] = pos.as_slice() else {
        return usage_err(
            want_json,
            "usage: switchboard bug archive <report_id_or_path> [--raw-copy <dir>] [--inbox <dir>] [--archive-root <dir>] [--date <YYYY-MM-DD>] [--json]",
        );
    };
    let paths = BugPaths::from_env();
    let inbox = flag_value(args, "--inbox")
        .map(PathBuf::from)
        .unwrap_or_else(|| paths.inbox.clone());
    let archive_root = flag_value(args, "--archive-root")
        .map(PathBuf::from)
        .unwrap_or_else(|| inbox.join("_archive"));
    let date = flag_value(args, "--date")
        .map(str::to_string)
        .unwrap_or_else(|| format_utc_date(SystemClock.now()));

    let orig = if Path::new(id_or_path).is_file() {
        PathBuf::from(id_or_path)
    } else {
        let found = match intake::scan(&inbox, &[]) {
            Ok(f) => f,
            Err(e) => return core_err(want_json, &e),
        };
        let Some(hit) = found.into_iter().find(|f| f.id == *id_or_path) else {
            return code_err(
                want_json,
                ErrorCode::NotFound,
                &format!("no zip in `{}` with id `{id_or_path}`", inbox.display()),
                1,
            );
        };
        hit.path
    };

    let raw_copy = match flag_value(args, "--raw-copy") {
        Some(d) => PathBuf::from(d),
        None => {
            if let Ok(text) = read_report_text(&paths, id_or_path) {
                if let Ok(rep) = serde_json::from_str::<Report>(&text) {
                    PathBuf::from(rep.raw_copy)
                } else {
                    return usage_err(
                        want_json,
                        "switchboard bug archive: pass `--raw-copy <dir>` or store a valid report JSON",
                    );
                }
            } else {
                return usage_err(
                    want_json,
                    "switchboard bug archive: `--raw-copy <dir>` is required when report JSON is absent",
                );
            }
        }
    };

    let archived = match intake::archive(&orig, &raw_copy, &archive_root, &date) {
        Ok(p) => p,
        Err(e) => return core_err(want_json, &e),
    };

    if want_json {
        print_json(&json!({
            "archived_path": archived,
            "archived_on": date,
        }));
    } else {
        println!("{}", archived.display());
    }
    ExitCode::SUCCESS
}

fn cmd_next(args: &[&str], want_json: bool) -> ExitCode {
    if !positional(args).is_empty() {
        return usage_err(
            want_json,
            "usage: switchboard bug next [--machine <m>] [--state-remote <r>] [--json]",
        );
    }
    let paths = BugPaths::from_env();
    let bugs = match intake::read_bugs(&paths.ledger) {
        Ok(b) => b,
        Err(e) => return core_err(want_json, &e),
    };

    let mut claimed_owned: Vec<(String, u64)> = Vec::new();
    if let Some(remote) = resolve_state_remote(flag_value(args, "--state-remote")) {
        let store = claim_store(remote, &paths.data);
        let mut repos: Vec<&str> = bugs.iter().map(|b| b.repo.as_str()).collect();
        repos.sort_unstable();
        repos.dedup();
        for repo in repos {
            if let Ok(list) = store.list(repo) {
                for c in list {
                    claimed_owned.push((repo.to_string(), c.issue));
                }
            }
        }
    }
    let claimed_refs: Vec<(&str, u64)> = claimed_owned
        .iter()
        .map(|(r, i)| (r.as_str(), *i))
        .collect();

    match fix::next(&bugs, &claimed_refs) {
        Some(b) => {
            if want_json {
                print_json(&json!({
                    "bug": b.id,
                    "row": b,
                }));
            } else {
                println!("{} ({})", b.id, b.severity);
            }
            ExitCode::SUCCESS
        }
        None => {
            if want_json {
                print_json(&json!({ "bug": Value::Null }));
            }
            ExitCode::from(NOT_NOW_EXIT as u8)
        }
    }
}

fn cmd_job(args: &[&str], want_json: bool) -> ExitCode {
    let pos = positional(args);
    let [bug_id] = pos.as_slice() else {
        return usage_err(
            want_json,
            "usage: switchboard bug job <bug_id> --lane <lane> --out <job_dir> [--clone <path>] [--scope <glob,...>] [--repro-test <path>] [--repro-cmd <cmd>] [--owners <file>] [--json]",
        );
    };
    let Some(lane) = flag_value(args, "--lane") else {
        return usage_err(want_json, "switchboard bug job: `--lane` is required");
    };
    let Some(out_raw) = flag_value(args, "--out") else {
        return usage_err(want_json, "switchboard bug job: `--out` is required");
    };

    let paths = BugPaths::from_env();
    let bugs = match intake::read_bugs(&paths.ledger) {
        Ok(b) => b,
        Err(e) => return core_err(want_json, &e),
    };
    let Some(bug) = bugs.iter().find(|b| b.id == *bug_id) else {
        return code_err(
            want_json,
            ErrorCode::NotFound,
            &format!("no bug `{bug_id}` in ledger"),
            1,
        );
    };
    let owners = match load_owners(&paths, flag_value(args, "--owners")) {
        Ok(o) => o,
        Err(e) => return core_err(want_json, &e),
    };
    let Some(owner) = owners.iter().find(|o| o.repo == bug.repo) else {
        return code_err(
            want_json,
            ErrorCode::NotFound,
            &format!("no owner row for repo `{}`", bug.repo),
            1,
        );
    };

    let sidecar = load_repro_sidecar(&paths.data, &bug.id);
    let repro_opt: Option<Repro> = if let Some(test_arg) = flag_value(args, "--repro-test") {
        let cmd = flag_value(args, "--repro-cmd")
            .map(str::to_string)
            .or_else(|| sidecar.as_ref().map(|s| s.cmd.clone()))
            .unwrap_or_else(|| owner.test_cmd.clone());
        Some(Repro {
            test: test_arg.to_string(),
            cmd,
        })
    } else if let Some(sc) = sidecar {
        Some(Repro {
            test: sc.test,
            cmd: flag_value(args, "--repro-cmd")
                .map(str::to_string)
                .unwrap_or(sc.cmd),
        })
    } else if bug.status == "reproduced" {
        Some(Repro {
            test: fix::repro_path(owner, bug),
            cmd: flag_value(args, "--repro-cmd")
                .map(str::to_string)
                .unwrap_or_else(|| owner.test_cmd.clone()),
        })
    } else {
        None
    };

    let scope: Vec<String> = flag_value(args, "--scope")
        .map(|s| {
            s.split(',')
                .map(str::trim)
                .filter(|g| !g.is_empty())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();

    let clone = flag_value(args, "--clone")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            let name = bug.repo.rsplit('/').next().unwrap_or(&bug.repo);
            let c = dev_root().join(name);
            if c.exists() {
                c
            } else {
                PathBuf::from(".")
            }
        });

    let req = Request {
        bug,
        owner,
        lane,
        repro: repro_opt.as_ref(),
        scope: &scope,
    };
    let built = match fix::job(&req, &ShellMain { clone }) {
        Ok(j) => j,
        Err(refusal) => return refusal_err(want_json, &refusal),
    };

    let out_dir = Path::new(out_raw);
    if let Err(e) = fs::create_dir_all(out_dir) {
        return core_err(
            want_json,
            &CoreError::Io(format!("{}: {e}", out_dir.display())),
        );
    }
    let brief_path = out_dir.join(format!("{}.md", built.id));
    if let Err(e) = write_whole(&brief_path, built.brief.as_bytes()) {
        return core_err(want_json, &e);
    }
    let mut job_val = match serde_json::to_value(&built) {
        Ok(v) => v,
        Err(e) => return core_err(want_json, &CoreError::Parse(e.to_string())),
    };
    if let Some(obj) = job_val.as_object_mut() {
        obj.insert(
            "prompt_file".into(),
            Value::String(brief_path.to_string_lossy().into_owned()),
        );
    }
    let mut job_bytes = match serde_json::to_vec_pretty(&job_val) {
        Ok(b) => b,
        Err(e) => return core_err(want_json, &CoreError::Parse(e.to_string())),
    };
    job_bytes.push(b'\n');
    let job_path = out_dir.join(format!("{}.json", built.id));
    if let Err(e) = write_whole(&job_path, &job_bytes) {
        return core_err(want_json, &e);
    }
    if flag_value(args, "--repro-test").is_some() {
        if let Some(ref rep) = repro_opt {
            let sc_path = repro_sidecar_path(&paths.data, &bug.id);
            if let Some(parent) = sc_path.parent() {
                let _ = fs::create_dir_all(parent);
            }
            if let Ok(mut sc_bytes) = serde_json::to_vec_pretty(&StoredRepro {
                test: rep.test.clone(),
                cmd: rep.cmd.clone(),
            }) {
                sc_bytes.push(b'\n');
                let _ = write_whole(&sc_path, &sc_bytes);
            }
        }
    }

    if want_json {
        print_json(&job_val);
    } else {
        println!("wrote {} (stage={})", job_path.display(), built.stage);
    }
    ExitCode::SUCCESS
}

fn refusal_err(want_json: bool, refusal: &Refusal) -> ExitCode {
    let msg = match refusal {
        Refusal::NoSignature => "bug has no error signature".to_string(),
        Refusal::NoTestCmd => "owner row has no test_cmd".to_string(),
        Refusal::NotRed { exit, signature } => {
            format!("repro command was not red on main (exit={exit}, signature=`{signature}`)")
        }
        Refusal::NoScope => "fix job requires `--scope <glob,...>`".to_string(),
        Refusal::TouchesRepro(g) => format!("scope glob `{g}` would touch the repro test"),
        Refusal::UnsupportedGlob(g) => format!("unsupported glob `{g}`"),
        Refusal::BriefTooLong(n) => format!("bug job brief is {n} bytes (over 16000 limit)"),
        Refusal::Run(err) => return core_err(want_json, err),
    };
    code_err(want_json, ErrorCode::Refused, &msg, 1)
}

fn cmd_attempts(args: &[&str], want_json: bool) -> ExitCode {
    let pos = positional(args);
    let [bug_id] = pos.as_slice() else {
        return usage_err(
            want_json,
            "usage: switchboard bug attempts <bug_id> [--diff-file <path>...] [--spec <bug-loop.json>] [--json]",
        );
    };
    let paths = BugPaths::from_env();
    if let Some(parent) = paths.ledger.parent().filter(|p| !p.as_os_str().is_empty()) {
        if let Err(e) = fs::create_dir_all(parent) {
            return core_err(
                want_json,
                &CoreError::Io(format!("{}: {e}", parent.display())),
            );
        }
    }

    let diff_files = flag_values(args, "--diff-file");
    let mut diffs: Vec<String> = Vec::new();
    if !diff_files.is_empty() {
        for df in diff_files {
            match fs::read_to_string(df) {
                Ok(s) => diffs.push(s),
                Err(e) => return core_err(want_json, &CoreError::Io(format!("{df}: {e}"))),
            }
        }
    } else {
        let dir = paths.data.join("bug-attempts").join(bug_slug(bug_id));
        if dir.is_dir() {
            let mut entries: Vec<PathBuf> = match fs::read_dir(&dir) {
                Ok(rd) => rd
                    .filter_map(|e| e.ok().map(|x| x.path()))
                    .filter(|p| p.extension().and_then(|x| x.to_str()) == Some("diff"))
                    .collect(),
                Err(e) => {
                    return core_err(want_json, &CoreError::Io(format!("{}: {e}", dir.display())))
                }
            };
            entries.sort();
            for p in entries {
                match fs::read_to_string(&p) {
                    Ok(s) => diffs.push(s),
                    Err(e) => {
                        return core_err(want_json, &CoreError::Io(format!("{}: {e}", p.display())))
                    }
                }
            }
        }
    }

    let _lock = match FileLock::take(&paths.ledger, Duration::from_secs(10)) {
        Ok(g) => g,
        Err(e) => return core_err(want_json, &e),
    };
    let mut bugs = match intake::read_bugs(&paths.ledger) {
        Ok(b) => b,
        Err(e) => return core_err(want_json, &e),
    };
    let Some(idx) = bugs.iter().position(|b| b.id == *bug_id) else {
        return code_err(
            want_json,
            ErrorCode::NotFound,
            &format!("no bug `{bug_id}` in ledger"),
            1,
        );
    };

    let stop_opt = fix::attempts(&diffs);
    let has_repro = bugs[idx].status == "reproduced"
        || load_repro_sidecar(&paths.data, &bugs[idx].id).is_some();

    if let Some(stop) = stop_opt {
        let spec_path = flag_value(args, "--spec")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                let pipe = env::var_os("SWITCHBOARD_PIPELINE")
                    .filter(|v| !v.is_empty())
                    .map(PathBuf::from)
                    .unwrap_or_else(|| PathBuf::from("."));
                pipe.join("specs").join("bug-loop.json")
            });
        let loaded_spec = match spec::load(&spec_path) {
            Ok(s) => s,
            Err(e) => return core_err(want_json, &e),
        };
        let parked = match fix::park(
            &bugs[idx],
            has_repro,
            diffs.len(),
            &loaded_spec,
            &RunnerItems::new(&paths.data),
            SystemClock.now(),
        ) {
            Ok(p) => p,
            Err(e) => return core_err(want_json, &e),
        };
        bugs[idx] = parked.bug.clone();
        if let Err(e) = rewrite_bugs_unlocked(&paths.ledger, &bugs) {
            return core_err(want_json, &e);
        }
        if want_json {
            print_json(&json!({
                "ok": false,
                "stop": stop,
                "status": parked.bug.status,
                "attempts": parked.bug.attempts,
                "waiting_item": parked.item.id,
            }));
        } else {
            eprintln!(
                "{}: stopped ({:?}), status={}",
                parked.bug.id, stop, parked.bug.status
            );
        }
        return ExitCode::from(1);
    }

    bugs[idx].attempts = diffs.len() as u64;
    let attempts_now = bugs[idx].attempts;
    if let Err(e) = rewrite_bugs_unlocked(&paths.ledger, &bugs) {
        return core_err(want_json, &e);
    }
    if want_json {
        print_json(&json!({
            "ok": true,
            "attempts": attempts_now,
            "stop": Value::Null,
        }));
    } else {
        println!("{bug_id}: attempts={attempts_now} (continue)");
    }
    ExitCode::SUCCESS
}

fn rewrite_bugs_unlocked(ledger: &Path, bugs: &[Bug]) -> Result<(), CoreError> {
    let lines = bugs
        .iter()
        .map(|b| serde_json::to_string(b).map_err(|e| CoreError::Parse(e.to_string())))
        .collect::<Result<Vec<_>, _>>()?;
    line_file::rewrite(ledger, &lines)
}

fn cmd_lesson_check(args: &[&str], want_json: bool) -> ExitCode {
    let pos = positional(args);
    let [clone_raw] = pos.as_slice() else {
        return usage_err(
            want_json,
            "usage: switchboard bug lesson-check <clone> --range <base>..<head> --bug <bug_id> [--test <repro_test>] [--owners <file>] [--json]",
        );
    };
    let Some(range_raw) = flag_value(args, "--range") else {
        return usage_err(
            want_json,
            "switchboard bug lesson-check: `--range` is required",
        );
    };
    let (base, head) = match parse_two_dot_range(range_raw) {
        Ok(pair) => pair,
        Err(msg) => return usage_err(want_json, &format!("switchboard bug lesson-check: {msg}")),
    };
    let Some(bug_id) = flag_value(args, "--bug") else {
        return usage_err(
            want_json,
            "switchboard bug lesson-check: `--bug` is required",
        );
    };

    let paths = BugPaths::from_env();
    let test_path = match resolve_repro_test_for_bug(
        &paths,
        bug_id,
        flag_value(args, "--test"),
        flag_value(args, "--owners"),
    ) {
        Ok(t) => t,
        Err(e) => return core_err(want_json, &e),
    };

    let out = match Command::new("git")
        .arg("-C")
        .arg(clone_raw)
        .args(["diff", base, head, "--", "docs/pitfalls.md"])
        .output()
    {
        Ok(o) => o,
        Err(e) => return core_err(want_json, &CoreError::Io(format!("git diff: {e}"))),
    };
    if !out.status.success() {
        return core_err(
            want_json,
            &CoreError::Io(format!(
                "git diff {base} {head}: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            )),
        );
    }
    let diff = String::from_utf8_lossy(&out.stdout);

    match fix::lesson_check(&diff, bug_id, &test_path) {
        Ok(class_id) => {
            if want_json {
                print_json(&json!({
                    "ok": true,
                    "bug": bug_id,
                    "class_id": class_id,
                    "test": test_path,
                }));
            } else {
                println!("lesson-check: ok (class={class_id})");
            }
            ExitCode::SUCCESS
        }
        Err(err) => {
            let msg = match err {
                LessonError::NoLine => format!(
                    "docs/pitfalls.md has no added `bug: {bug_id} class: <id> test: {test_path}` line"
                ),
                LessonError::ManyLines(n) => {
                    format!("docs/pitfalls.md added {n} lesson lines (expected 1)")
                }
                LessonError::TooLong(words) => {
                    format!("docs/pitfalls.md lesson adds {words} words (max 60)")
                }
            };
            code_err(want_json, ErrorCode::Refused, &msg, 1)
        }
    }
}

fn resolve_repro_test_for_bug(
    paths: &BugPaths,
    bug_id: &str,
    explicit: Option<&str>,
    owners_override: Option<&str>,
) -> Result<String, CoreError> {
    if let Some(t) = explicit {
        return Ok(t.to_string());
    }
    if let Some(sc) = load_repro_sidecar(&paths.data, bug_id) {
        return Ok(sc.test);
    }
    let bugs = intake::read_bugs(&paths.ledger)?;
    let bug = bugs
        .iter()
        .find(|b| b.id == bug_id)
        .ok_or_else(|| CoreError::Refused(format!("no bug `{bug_id}` in ledger")))?;
    let owners = load_owners(paths, owners_override)?;
    let owner = owners
        .iter()
        .find(|o| o.repo == bug.repo)
        .ok_or_else(|| CoreError::Refused(format!("no owner row for `{}`", bug.repo)))?;
    Ok(fix::repro_path(owner, bug))
}

fn parse_patterns_arg(raw: &str) -> Result<Vec<String>, CoreError> {
    let as_path = Path::new(raw);
    let text = if as_path.is_file() {
        fs::read_to_string(as_path)
            .map_err(|e| CoreError::Io(format!("{}: {e}", as_path.display())))?
    } else {
        raw.to_string()
    };
    serde_json::from_str::<Vec<String>>(&text)
        .map_err(|e| CoreError::Parse(format!("patterns JSON array: {e}")))
}

fn cmd_signature_check(args: &[&str], want_json: bool) -> ExitCode {
    let pos = positional(args);
    let [clone_raw] = pos.as_slice() else {
        return usage_err(
            want_json,
            "usage: switchboard bug signature-check <clone> --base <base> --head <head> --patterns <json_or_file> [--class-id <id>] [--json]",
        );
    };
    let Some(base) = flag_value(args, "--base") else {
        return usage_err(
            want_json,
            "switchboard bug signature-check: `--base` is required",
        );
    };
    let Some(head) = flag_value(args, "--head") else {
        return usage_err(
            want_json,
            "switchboard bug signature-check: `--head` is required",
        );
    };
    if base.starts_with('-') || head.starts_with('-') {
        return usage_err(
            want_json,
            "switchboard bug signature-check: `--base` and `--head` must not start with `-`",
        );
    }
    let Some(patterns_raw) = flag_value(args, "--patterns") else {
        return usage_err(
            want_json,
            "switchboard bug signature-check: `--patterns` is required",
        );
    };
    let patterns = match parse_patterns_arg(patterns_raw) {
        Ok(p) => p,
        Err(e) => return core_err(want_json, &e),
    };

    let grep = GitGrep {
        clone: PathBuf::from(clone_raw),
    };
    let files = match grep.changed(base, head) {
        Ok(f) => f,
        Err(e) => return core_err(want_json, &e),
    };

    match fix::signature_check(&grep, &patterns, &files, base, head) {
        Ok(Ok(())) => {
            if let Some(class_id) = flag_value(args, "--class-id") {
                let paths = BugPaths::from_env();
                if let Err(e) = save_bug_class(&paths.classes_file, class_id, &patterns) {
                    return core_err(want_json, &e);
                }
            }
            if want_json {
                print_json(&json!({
                    "ok": true,
                    "patterns": patterns,
                    "files": files,
                }));
            } else {
                println!("signature-check: ok");
            }
            ExitCode::SUCCESS
        }
        Ok(Err(err)) => {
            let msg = match err {
                SignatureError::Count(n) => format!("expected 2..=4 patterns, got {n}"),
                SignatureError::MissesBase(p) => format!("pattern `{p}` did not match at base"),
                SignatureError::HitsHead(p) => format!("pattern `{p}` still matched at head"),
            };
            code_err(want_json, ErrorCode::Refused, &msg, 1)
        }
        Err(core) => core_err(want_json, &core),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct StoredBugClass {
    class_id: String,
    signatures: Vec<String>,
}

fn load_bug_classes(path: &Path) -> Result<BTreeMap<String, Vec<String>>, CoreError> {
    if !path.is_file() {
        return Ok(BTreeMap::new());
    }
    let raw =
        fs::read_to_string(path).map_err(|e| CoreError::Io(format!("{}: {e}", path.display())))?;
    let val: Value = serde_json::from_str(&raw)
        .map_err(|e| CoreError::Parse(format!("{}: {e}", path.display())))?;
    let mut out = BTreeMap::new();
    match val {
        Value::Array(items) => {
            for item in items {
                let entry: StoredBugClass = serde_json::from_value(item)
                    .map_err(|e| CoreError::Parse(format!("{}: {e}", path.display())))?;
                out.insert(entry.class_id, entry.signatures);
            }
        }
        Value::Object(map) => {
            for (k, v) in map {
                if let Some(arr) = v.get("signatures").and_then(Value::as_array) {
                    let sigs = arr
                        .iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect();
                    out.insert(k, sigs);
                } else if let Some(arr) = v.as_array() {
                    let sigs = arr
                        .iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect();
                    out.insert(k, sigs);
                }
            }
        }
        _ => {}
    }
    Ok(out)
}

fn save_bug_class(path: &Path, class_id: &str, signatures: &[String]) -> Result<(), CoreError> {
    let mut map = load_bug_classes(path)?;
    map.insert(class_id.to_string(), signatures.to_vec());
    let list: Vec<StoredBugClass> = map
        .into_iter()
        .map(|(class_id, signatures)| StoredBugClass {
            class_id,
            signatures,
        })
        .collect();
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)
            .map_err(|e| CoreError::Io(format!("{}: {e}", parent.display())))?;
    }
    let mut bytes =
        serde_json::to_vec_pretty(&list).map_err(|e| CoreError::Parse(e.to_string()))?;
    bytes.push(b'\n');
    write_whole(path, &bytes)
}

fn cmd_status_row(args: &[&str], want_json: bool) -> ExitCode {
    let pos = positional(args);
    let [bug_id] = pos.as_slice() else {
        return usage_err(
            want_json,
            "usage: switchboard bug status-row <bug_id> --clone <clone> [--branch <branch>] [--area <area>] [--test <repro_test>] [--owners <file>] [--write] [--json]",
        );
    };
    let Some(clone_raw) = flag_value(args, "--clone") else {
        return usage_err(
            want_json,
            "switchboard bug status-row: `--clone` is required",
        );
    };
    let clone = Path::new(clone_raw);
    let branch = flag_value(args, "--branch").unwrap_or("HEAD");
    if branch.starts_with('-') {
        return usage_err(
            want_json,
            "switchboard bug status-row: `--branch` must not start with `-`",
        );
    }

    let paths = BugPaths::from_env();
    let repro_test = match resolve_repro_test_for_bug(
        &paths,
        bug_id,
        flag_value(args, "--test"),
        flag_value(args, "--owners"),
    ) {
        Ok(t) => t,
        Err(e) => return core_err(want_json, &e),
    };

    let parent_sha = match resolve_parent_short_sha(clone, branch) {
        Ok(s) => s,
        Err(e) => return core_err(want_json, &e),
    };

    let want_write = has_flag(args, "--write") || flag_value(args, "--area").is_some();
    let status_file = fix::status_path(clone);

    let text = if want_write {
        let existing = fs::read_to_string(&status_file).unwrap_or_default();
        let area = flag_value(args, "--area").unwrap_or(bug_id);
        let row = StatusRow::fixed(area, &repro_test, &parent_sha);
        let updated = fix::put_status_row(&existing, &row);
        if let Some(parent_dir) = status_file.parent() {
            if let Err(e) = fs::create_dir_all(parent_dir) {
                return core_err(
                    want_json,
                    &CoreError::Io(format!("{}: {e}", parent_dir.display())),
                );
            }
        }
        if let Err(e) = write_whole(&status_file, updated.as_bytes()) {
            return core_err(want_json, &e);
        }
        updated
    } else if flag_value(args, "--branch").is_some() {
        let spec = format!("{branch}:docs/STATUS.md");
        match Command::new("git")
            .arg("-C")
            .arg(clone)
            .args(["show", &spec])
            .output()
        {
            Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout).into_owned(),
            _ => fs::read_to_string(&status_file).unwrap_or_default(),
        }
    } else {
        fs::read_to_string(&status_file).unwrap_or_default()
    };

    let ok = fix::status_row_ok(&text, &repro_test, &parent_sha);
    if want_json {
        print_json(&json!({
            "ok": ok,
            "bug": bug_id,
            "repro_test": repro_test,
            "parent": parent_sha,
        }));
    } else if ok {
        println!("status-row: ok ({repro_test} @ {parent_sha})");
    } else {
        eprintln!("status-row: missing or mismatched row for {repro_test} @ {parent_sha}");
    }

    if ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}

fn resolve_parent_short_sha(clone: &Path, branch: &str) -> Result<String, CoreError> {
    let parent_spec = format!("{branch}~1");
    let out = Command::new("git")
        .arg("-C")
        .arg(clone)
        .args([
            "rev-parse",
            "--short=7",
            "--verify",
            "--end-of-options",
            &parent_spec,
        ])
        .output()
        .map_err(|e| CoreError::Io(format!("git rev-parse: {e}")))?;
    if out.status.success() {
        return Ok(String::from_utf8_lossy(&out.stdout).trim().to_string());
    }
    let head = Command::new("git")
        .arg("-C")
        .arg(clone)
        .args([
            "rev-parse",
            "--short=7",
            "--verify",
            "--end-of-options",
            branch,
        ])
        .output()
        .map_err(|e| CoreError::Io(format!("git rev-parse: {e}")))?;
    if !head.status.success() {
        return Err(CoreError::Refused(format!(
            "unknown branch or commit `{branch}`: {}",
            String::from_utf8_lossy(&head.stderr).trim()
        )));
    }
    Ok(String::from_utf8_lossy(&head.stdout).trim().to_string())
}

struct DevRootSearch {
    root: PathBuf,
}

impl Search for DevRootSearch {
    fn hits(&self, repo: &str, pattern: &str) -> Result<bool, CoreError> {
        let name = repo.rsplit('/').next().unwrap_or(repo);
        let clone = self.root.join(name);
        if !clone.is_dir() {
            return Ok(false);
        }
        let out = Command::new("git")
            .arg("-C")
            .arg(&clone)
            .args(["grep", "-E", "-q", "-e", pattern, "HEAD", "--"])
            .output()
            .map_err(|e| CoreError::Io(format!("git grep: {e}")))?;
        match out.status.code() {
            Some(0) => Ok(true),
            Some(1) => Ok(false),
            other => Err(CoreError::Io(format!(
                "git grep in `{}` exited {other:?}: {}",
                clone.display(),
                String::from_utf8_lossy(&out.stderr).trim()
            ))),
        }
    }
}

fn cmd_sweep(args: &[&str], want_json: bool) -> ExitCode {
    let pos = positional(args);
    let [class_id] = pos.as_slice() else {
        return usage_err(
            want_json,
            "usage: switchboard bug sweep <class_id> [--patterns <json_or_file>] [--siblings <repo,repo>] [--owners <file>] [--json]",
        );
    };
    let paths = BugPaths::from_env();
    let signatures: Vec<String> = match flag_value(args, "--patterns") {
        Some(raw) => match parse_patterns_arg(raw) {
            Ok(p) => p,
            Err(e) => return core_err(want_json, &e),
        },
        None => match load_bug_classes(&paths.classes_file) {
            Ok(mut map) => map.remove(*class_id).unwrap_or_default(),
            Err(e) => return core_err(want_json, &e),
        },
    };
    if signatures.is_empty() {
        if want_json {
            print_json(&json!({
                "class_id": class_id,
                "repos": [],
                "queued": [],
            }));
        } else {
            println!("{class_id}: no signatures to sweep");
        }
        return ExitCode::from(NOT_NOW_EXIT as u8);
    }

    let siblings: Vec<String> = match flag_value(args, "--siblings") {
        Some(s) => s
            .split(',')
            .map(str::trim)
            .filter(|r| !r.is_empty())
            .map(str::to_string)
            .collect(),
        None => match load_owners(&paths, flag_value(args, "--owners")) {
            Ok(rows) => {
                let mut all = Vec::new();
                for row in rows {
                    for sib in row.siblings {
                        if !all.contains(&sib) {
                            all.push(sib);
                        }
                    }
                }
                all
            }
            Err(_) => Vec::new(),
        },
    };

    let mut snap_issues = Vec::new();
    if let Ok(snaps) = SnapshotStore::new(&paths.data).load_all() {
        for snap in snaps {
            for issue in snap.issues {
                snap_issues.push((snap.repo.clone(), issue));
            }
        }
    }

    let search = DevRootSearch { root: dev_root() };
    let res = match sweep::sweep(&search, class_id, &signatures, &siblings, &snap_issues) {
        Ok(r) => r,
        Err(e) => return core_err(want_json, &e),
    };

    let repos_json: Vec<Value> = res
        .repos
        .iter()
        .map(|r| json!({ "repo": r.repo, "hits": r.hits, "queued": r.queued }))
        .collect();

    if want_json {
        print_json(&json!({
            "class_id": class_id,
            "repos": repos_json,
            "queued": res.queue,
        }));
    } else {
        println!(
            "{class_id}: swept {} sibling(s), queued {}",
            res.repos.len(),
            res.queue.len()
        );
    }
    ExitCode::SUCCESS
}

fn print_json(value: &Value) {
    if let Ok(text) = serde_json::to_string_pretty(value) {
        println!("{text}");
    }
}

fn usage_err(want_json: bool, message: &str) -> ExitCode {
    code_err(want_json, ErrorCode::Usage, message, 2)
}

fn code_err(want_json: bool, code: ErrorCode, message: &str, exit: u8) -> ExitCode {
    if want_json {
        let body = ErrorBody::new(code, message);
        print_json(&json!({ "error": body }));
    }
    eprintln!("{message}");
    ExitCode::from(exit)
}

fn core_err(want_json: bool, err: &CoreError) -> ExitCode {
    let body = ErrorBody::from(err);
    if want_json {
        print_json(&json!({ "error": body }));
    }
    eprintln!("{}", body.message);
    ExitCode::from(1)
}
