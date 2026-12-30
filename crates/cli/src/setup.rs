//! `switchboard setup` and `switchboard doctor` (#494, part 4).
//!
//! Adapted with attribution from `storytold/craft-anything` at `2e7f276`
//! (`crates/setup/src/{clients,plan,doctor}.rs`, MIT OR Apache-2.0).
//!
//! `switchboard setup [--dry-run] [--client <c>] [--exe <path>] [--json]` registers
//! `switchboard mcp` in each supported MCP agent client configuration (`claude-code`,
//! `claude-desktop`, `codex`) as a transaction: plan, diff, byte-identical `.switchboard.bak`
//! backup, atomic write through `lock::write_whole`, re-read validation, and rollback on failure.
//! Client config paths resolve exclusively through `switchboard_core::platform::mcp_client_paths`
//! (R04).
//!
//! `switchboard doctor [--exe <path>] [--json]` spawns `<exe> mcp` over stdio and checks
//! `initialize` and `tools/list`, naming the exact failed step (`spawn`, `initialize`, or
//! `tools/list`) on failure.

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

use serde::Serialize;
use serde_json::{json, Value};
use switchboard_core::error::{ErrorBody, ErrorCode};
use switchboard_core::lock;
use switchboard_core::platform::{
    current_os, mcp_client_paths, McpClientConfigFormat, McpClientPath, Os,
};
use switchboard_core::rules;

/// Planned registration change for one MCP client config file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ClientPlan {
    pub client: String,
    pub path: PathBuf,
    pub backup_path: PathBuf,
    #[serde(skip)]
    pub format: Option<McpClientConfigFormat>,
    pub existed: bool,
    pub changed: bool,
    #[serde(skip)]
    pub before_bytes: Option<Vec<u8>>,
    #[serde(skip)]
    pub after_bytes: Vec<u8>,
    pub diff: String,
}

/// Result of `switchboard doctor`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DoctorReport {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub failed_step: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub protocol_version: Option<String>,
    pub tools: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

fn backup_path_for(path: &Path) -> PathBuf {
    let mut os = path.as_os_str().to_owned();
    os.push(".switchboard.bak");
    PathBuf::from(os)
}

fn toml_section_name(line: &str) -> Option<&str> {
    let t = line.trim();
    if !t.starts_with('[') || t.starts_with("[[") {
        return None;
    }
    let close = t.find(']')?;
    let rest = t[close + 1..].trim();
    if !rest.is_empty() && !rest.starts_with('#') {
        return None;
    }
    Some(t[1..close].trim())
}

fn escape_toml_basic_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Render an updated JSON client config (`claude-code` or `claude-desktop`), preserving existing
/// top-level keys and sibling `mcpServers` entries.
pub fn render_json(existing: Option<&str>, exe: &str) -> Result<String, String> {
    let mut root: Value = match existing {
        Some(raw) if !raw.trim().is_empty() => {
            serde_json::from_str(raw).map_err(|e| format!("invalid JSON config: {e}"))?
        }
        _ => json!({}),
    };
    let Some(obj) = root.as_object_mut() else {
        return Err("JSON config root must be an object".to_string());
    };
    let servers = obj.entry("mcpServers").or_insert_with(|| json!({}));
    let Some(servers_obj) = servers.as_object_mut() else {
        return Err("JSON config `mcpServers` must be an object".to_string());
    };
    servers_obj.insert(
        "switchboard".to_string(),
        json!({
            "command": exe,
            "args": ["mcp"],
        }),
    );
    let mut text = serde_json::to_string_pretty(&root).map_err(|e| e.to_string())?;
    text.push('\n');
    Ok(text)
}

/// Render an updated TOML client config (`codex`), replacing `[mcp_servers.switchboard]` while
/// preserving comments, other sections, and subtables such as `[mcp_servers.switchboard.env]`.
pub fn render_toml(existing: Option<&str>, exe: &str) -> Result<String, String> {
    if let Some(raw) = existing {
        check_toml_syntax(raw)?;
    }
    let block = format!(
        "[mcp_servers.switchboard]\ncommand = {}\nargs = [\"mcp\"]\n",
        escape_toml_basic_string(exe)
    );
    let Some(raw) = existing.filter(|s| !s.trim().is_empty()) else {
        return Ok(block);
    };
    let normalized = raw.replace("\r\n", "\n");
    let mut out_lines: Vec<String> = Vec::new();
    let mut in_target = false;
    let mut replaced = false;

    for line in normalized.lines() {
        if let Some(section) = toml_section_name(line) {
            if section == "mcp_servers.switchboard" {
                if !replaced {
                    for b in block.lines() {
                        out_lines.push(b.to_string());
                    }
                    replaced = true;
                }
                in_target = true;
                continue;
            }
            in_target = false;
        }
        if !in_target {
            out_lines.push(line.to_string());
        }
    }

    if !replaced {
        if !out_lines.last().is_some_and(|l| l.trim().is_empty()) {
            out_lines.push(String::new());
        }
        for b in block.lines() {
            out_lines.push(b.to_string());
        }
    }
    let mut joined = out_lines.join("\n");
    if !joined.ends_with('\n') {
        joined.push('\n');
    }
    Ok(joined)
}

fn check_toml_syntax(raw: &str) -> Result<(), String> {
    for (idx, line) in raw.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if trimmed.starts_with('[') {
            let valid_table = if trimmed.starts_with("[[") {
                trimmed.find("]]").is_some_and(|close| {
                    let rest = trimmed[close + 2..].trim();
                    rest.is_empty() || rest.starts_with('#')
                })
            } else {
                toml_section_name(trimmed).is_some_and(|name| !name.is_empty())
            };
            if !valid_table {
                return Err(format!("invalid TOML section header on line {}", idx + 1));
            }
            continue;
        }
        if !trimmed.contains('=') {
            return Err(format!("invalid TOML line {}: missing `=`", idx + 1));
        }
    }
    Ok(())
}

/// Validate a rendered/re-read config file against the expected `exe` registration.
pub fn validate_cfg(
    format: McpClientConfigFormat,
    text: &str,
    expected_exe: &str,
) -> Result<(), String> {
    match format {
        McpClientConfigFormat::Json => {
            let v: Value =
                serde_json::from_str(text).map_err(|e| format!("re-read JSON invalid: {e}"))?;
            let entry = &v["mcpServers"]["switchboard"];
            if entry["command"].as_str() != Some(expected_exe) {
                return Err("re-read JSON missing mcpServers.switchboard.command".to_string());
            }
            if entry["args"] != json!(["mcp"]) {
                return Err("re-read JSON missing mcpServers.switchboard.args".to_string());
            }
            Ok(())
        }
        McpClientConfigFormat::Toml => {
            check_toml_syntax(text)?;
            let expected_cmd = format!("command = {}", escape_toml_basic_string(expected_exe));
            let mut in_target = false;
            let mut saw_cmd = false;
            let mut saw_args = false;
            for line in text.lines() {
                if let Some(sec) = toml_section_name(line) {
                    in_target = sec == "mcp_servers.switchboard";
                    continue;
                }
                if in_target {
                    let t = line.trim();
                    if t == expected_cmd {
                        saw_cmd = true;
                    } else if t == "args = [\"mcp\"]" {
                        saw_args = true;
                    }
                }
            }
            if !saw_cmd || !saw_args {
                return Err(
                    "re-read TOML missing [mcp_servers.switchboard] command or args".to_string(),
                );
            }
            Ok(())
        }
    }
}

fn line_diff(path: &Path, before: Option<&str>, after: &str) -> String {
    let before_str = before.unwrap_or("");
    if before.is_some() && before_str == after {
        return String::new();
    }
    let label = path.display();
    let mut out = format!("--- {label} (before)\n+++ {label} (after)\n");
    for line in before_str.lines() {
        if !after.lines().any(|a| a == line) {
            out.push_str(&format!("-{line}\n"));
        }
    }
    for line in after.lines() {
        if !before_str.lines().any(|b| b == line) {
            out.push_str(&format!("+{line}\n"));
        }
    }
    out
}

/// Build the setup plan for all matching clients without modifying any file on disk.
pub fn plan_setup(
    os: Os,
    home: &Path,
    appdata: Option<&Path>,
    exe: &str,
    client_filter: Option<&str>,
) -> Result<Vec<ClientPlan>, String> {
    let all: Vec<McpClientPath> = mcp_client_paths(os, home, appdata);
    let selected: Vec<McpClientPath> = match client_filter {
        None => all,
        Some(want) => {
            let matched: Vec<McpClientPath> =
                all.into_iter().filter(|c| c.client == want).collect();
            if matched.is_empty() {
                return Err(format!(
                    "unknown client `{want}` (choose claude-code, claude-desktop, or codex)"
                ));
            }
            matched
        }
    };

    let mut plans = Vec::with_capacity(selected.len());
    for target in selected {
        let before_bytes = match std::fs::read(&target.path) {
            Ok(bytes) => Some(bytes),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(format!("{}: {e}", target.path.display())),
        };
        let before_text = match &before_bytes {
            Some(b) => Some(
                std::str::from_utf8(b)
                    .map_err(|e| format!("{}: not valid UTF-8: {e}", target.path.display()))?,
            ),
            None => None,
        };
        let after_text = match target.format {
            McpClientConfigFormat::Json => render_json(before_text, exe)
                .map_err(|e| format!("{}: {e}", target.path.display()))?,
            McpClientConfigFormat::Toml => render_toml(before_text, exe)
                .map_err(|e| format!("{}: {e}", target.path.display()))?,
        };
        let after_bytes = after_text.as_bytes().to_vec();
        let changed = before_bytes.as_deref() != Some(after_bytes.as_slice());
        let diff = if changed {
            line_diff(&target.path, before_text, &after_text)
        } else {
            String::new()
        };
        plans.push(ClientPlan {
            client: target.client.to_string(),
            path: target.path.clone(),
            backup_path: backup_path_for(&target.path),
            format: Some(target.format),
            existed: before_bytes.is_some(),
            changed,
            before_bytes,
            after_bytes,
            diff,
        });
    }
    Ok(plans)
}

/// Apply `plans` atomically: backup -> write -> re-read & validate -> rollback all modified
/// targets on any error.
pub fn apply_plan(plans: &[ClientPlan], expected_exe: &str) -> Result<(), String> {
    apply_plan_with_validator(plans, expected_exe, &|_, _| Ok(()))
}

/// `apply_plan` with an extra re-read validation hook so tests can inject post-write validation
/// failures and verify byte-identical rollback.
pub fn apply_plan_with_validator(
    plans: &[ClientPlan],
    expected_exe: &str,
    extra_check: &dyn Fn(&Path, &str) -> Result<(), String>,
) -> Result<(), String> {
    let mut applied: Vec<&ClientPlan> = Vec::new();
    for plan in plans {
        if !plan.changed {
            continue;
        }
        if let Some(parent) = plan.path.parent() {
            if let Err(e) = std::fs::create_dir_all(parent) {
                rollback_applied(&applied);
                return Err(format!("{}: {e}", parent.display()));
            }
        }
        if let Some(orig) = &plan.before_bytes {
            if let Err(e) = lock::write_whole(&plan.backup_path, orig) {
                rollback_applied(&applied);
                return Err(format!("backup {}: {e}", plan.backup_path.display()));
            }
        }
        if let Err(e) = lock::write_whole(&plan.path, &plan.after_bytes) {
            rollback_applied(&applied);
            return Err(format!("write {}: {e}", plan.path.display()));
        }
        applied.push(plan);

        let reread_result = std::fs::read_to_string(&plan.path)
            .map_err(|e| format!("re-read {}: {e}", plan.path.display()))
            .and_then(|text| {
                if let Some(fmt) = plan.format {
                    validate_cfg(fmt, &text, expected_exe)
                        .map_err(|e| format!("{}: {e}", plan.path.display()))?;
                }
                extra_check(&plan.path, &text)
                    .map_err(|e| format!("{}: {e}", plan.path.display()))?;
                Ok(())
            });
        if let Err(err) = reread_result {
            rollback_applied(&applied);
            return Err(format!("{err}; rolled back from backup"));
        }
    }
    Ok(())
}

fn rollback_applied(applied: &[&ClientPlan]) {
    for plan in applied.iter().rev() {
        match &plan.before_bytes {
            Some(orig) => {
                let bytes = std::fs::read(&plan.backup_path).unwrap_or_else(|_| orig.clone());
                let _ = lock::write_whole(&plan.path, &bytes);
            }
            None => {
                let _ = std::fs::remove_file(&plan.path);
            }
        }
    }
}

struct ChildGuard(std::process::Child);

impl Drop for ChildGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Spawn `<exe> mcp` and verify `initialize` and `tools/list` over stdio.
pub fn run_doctor(exe: &Path) -> DoctorReport {
    let child = match Command::new(exe)
        .arg("mcp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(c) => c,
        Err(e) => {
            return DoctorReport {
                ok: false,
                failed_step: Some("spawn".to_string()),
                protocol_version: None,
                tools: Vec::new(),
                error: Some(format!("spawn `{}`: {e}", exe.display())),
            };
        }
    };
    let mut guard = ChildGuard(child);
    let Some(mut stdin) = guard.0.stdin.take() else {
        return DoctorReport {
            ok: false,
            failed_step: Some("spawn".to_string()),
            protocol_version: None,
            tools: Vec::new(),
            error: Some("spawn: child stdin unavailable".to_string()),
        };
    };
    let Some(stdout) = guard.0.stdout.take() else {
        return DoctorReport {
            ok: false,
            failed_step: Some("spawn".to_string()),
            protocol_version: None,
            tools: Vec::new(),
            error: Some("spawn: child stdout unavailable".to_string()),
        };
    };
    let mut reader = BufReader::new(stdout);

    // Step 1: initialize
    let init_req = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": "2024-11-05",
            "capabilities": {},
            "clientInfo": { "name": "switchboard-doctor", "version": env!("CARGO_PKG_VERSION") }
        }
    });
    if let Err(e) = writeln!(stdin, "{init_req}").and_then(|()| stdin.flush()) {
        return DoctorReport {
            ok: false,
            failed_step: Some("initialize".to_string()),
            protocol_version: None,
            tools: Vec::new(),
            error: Some(format!("initialize: write failed: {e}")),
        };
    }
    let mut line = String::new();
    match reader.read_line(&mut line) {
        Ok(0) => {
            return DoctorReport {
                ok: false,
                failed_step: Some("initialize".to_string()),
                protocol_version: None,
                tools: Vec::new(),
                error: Some("initialize: server closed stdout without replying".to_string()),
            };
        }
        Err(e) => {
            return DoctorReport {
                ok: false,
                failed_step: Some("initialize".to_string()),
                protocol_version: None,
                tools: Vec::new(),
                error: Some(format!("initialize: read failed: {e}")),
            };
        }
        Ok(_) => {}
    }
    let init_val: Value = match serde_json::from_str(&line) {
        Ok(v) => v,
        Err(e) => {
            return DoctorReport {
                ok: false,
                failed_step: Some("initialize".to_string()),
                protocol_version: None,
                tools: Vec::new(),
                error: Some(format!("initialize: invalid JSON reply: {e}")),
            };
        }
    };
    let Some(protocol_version) = init_val["result"]["protocolVersion"]
        .as_str()
        .map(str::to_string)
    else {
        return DoctorReport {
            ok: false,
            failed_step: Some("initialize".to_string()),
            protocol_version: None,
            tools: Vec::new(),
            error: Some(format!(
                "initialize: missing result.protocolVersion in {}",
                line.trim()
            )),
        };
    };

    let notif = json!({ "jsonrpc": "2.0", "method": "notifications/initialized", "params": {} });
    let _ = writeln!(stdin, "{notif}");

    // Step 2: tools/list
    let list_req = json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "tools/list",
        "params": {}
    });
    if let Err(e) = writeln!(stdin, "{list_req}").and_then(|()| stdin.flush()) {
        return DoctorReport {
            ok: false,
            failed_step: Some("tools/list".to_string()),
            protocol_version: Some(protocol_version),
            tools: Vec::new(),
            error: Some(format!("tools/list: write failed: {e}")),
        };
    }
    line.clear();
    match reader.read_line(&mut line) {
        Ok(0) => {
            return DoctorReport {
                ok: false,
                failed_step: Some("tools/list".to_string()),
                protocol_version: Some(protocol_version),
                tools: Vec::new(),
                error: Some("tools/list: server closed stdout without replying".to_string()),
            };
        }
        Err(e) => {
            return DoctorReport {
                ok: false,
                failed_step: Some("tools/list".to_string()),
                protocol_version: Some(protocol_version),
                tools: Vec::new(),
                error: Some(format!("tools/list: read failed: {e}")),
            };
        }
        Ok(_) => {}
    }
    let list_val: Value = match serde_json::from_str(&line) {
        Ok(v) => v,
        Err(e) => {
            return DoctorReport {
                ok: false,
                failed_step: Some("tools/list".to_string()),
                protocol_version: Some(protocol_version),
                tools: Vec::new(),
                error: Some(format!("tools/list: invalid JSON reply: {e}")),
            };
        }
    };
    let Some(arr) = list_val["result"]["tools"].as_array() else {
        return DoctorReport {
            ok: false,
            failed_step: Some("tools/list".to_string()),
            protocol_version: Some(protocol_version),
            tools: Vec::new(),
            error: Some(format!(
                "tools/list: missing result.tools array in {}",
                line.trim()
            )),
        };
    };
    let tools: Vec<String> = arr
        .iter()
        .filter_map(|t| t["name"].as_str().map(str::to_string))
        .collect();
    for required in [
        "sky",
        "constellation",
        "star",
        "waiting",
        "reports",
        "budget",
    ] {
        if !tools.iter().any(|t| t == required) {
            return DoctorReport {
                ok: false,
                failed_step: Some("tools/list".to_string()),
                protocol_version: Some(protocol_version),
                tools,
                error: Some(format!(
                    "tools/list: missing required MCP tool `{required}`"
                )),
            };
        }
    }

    drop(stdin);
    let _ = guard.0.wait();
    DoctorReport {
        ok: true,
        failed_step: None,
        protocol_version: Some(protocol_version),
        tools,
        error: None,
    }
}

fn emit_error(
    code: ErrorCode,
    exit: u8,
    msg: &str,
    json_flag: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> ExitCode {
    if json_flag {
        let _ = writeln!(
            out,
            "{}",
            json!({ "error": ErrorBody::new(code, msg.to_string()) })
        );
    } else {
        let _ = writeln!(err, "{msg}");
    }
    ExitCode::from(exit)
}

/// Intercept `switchboard setup` and `switchboard doctor` before `cli::run`.
pub fn command(argv: &[String]) -> Option<ExitCode> {
    if argv.first().map(String::as_str) == Some("help")
        || argv
            .iter()
            .any(|w| matches!(w.as_str(), "--help" | "-h" | "--version" | "-V"))
    {
        return None;
    }
    let mut words = Vec::new();
    let mut json_flag = false;
    let mut i = 0;
    while i < argv.len() {
        match argv[i].as_str() {
            "--json" => json_flag = true,
            "--role" => {
                i += 2;
                continue;
            }
            w if w.starts_with("--role=") => {}
            w => words.push(w),
        }
        i += 1;
    }
    let first = words.first().copied()?;
    if first != "setup" && first != "doctor" {
        return None;
    }
    let mut out = std::io::stdout().lock();
    let mut err = std::io::stderr().lock();
    let cwd = std::env::current_dir().ok();
    let in_job_worktree = cwd.as_deref().is_none_or(rules::is_job_worktree);
    if first == "setup" {
        Some(setup_cli(
            &words[1..],
            json_flag,
            in_job_worktree,
            &mut out,
            &mut err,
        ))
    } else {
        Some(doctor_cli(&words[1..], json_flag, &mut out, &mut err))
    }
}

fn setup_cli(
    rest: &[&str],
    json_flag: bool,
    in_job_worktree: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> ExitCode {
    let mut dry_run = false;
    let mut client: Option<&str> = None;
    let mut exe_override: Option<String> = None;
    let mut i = 0;
    while i < rest.len() {
        match rest[i] {
            "--dry-run" => dry_run = true,
            "--client" => {
                let Some(val) = rest.get(i + 1).copied().filter(|v| !v.starts_with("--")) else {
                    return emit_error(
                        ErrorCode::Usage,
                        2,
                        "switchboard setup: --client needs a value",
                        json_flag,
                        out,
                        err,
                    );
                };
                client = Some(val);
                i += 2;
                continue;
            }
            "--exe" => {
                let Some(val) = rest.get(i + 1).copied().filter(|v| !v.starts_with("--")) else {
                    return emit_error(
                        ErrorCode::Usage,
                        2,
                        "switchboard setup: --exe needs a value",
                        json_flag,
                        out,
                        err,
                    );
                };
                exe_override = Some(val.to_string());
                i += 2;
                continue;
            }
            other => {
                return emit_error(
                    ErrorCode::Usage,
                    2,
                    &format!("switchboard setup: unexpected argument `{other}`"),
                    json_flag,
                    out,
                    err,
                );
            }
        }
        i += 1;
    }

    if !dry_run && in_job_worktree {
        return emit_error(
            ErrorCode::InJobWorktree,
            1,
            "switchboard setup: refused inside a job worktree",
            json_flag,
            out,
            err,
        );
    }

    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from);
    let Some(home) = home else {
        return emit_error(
            ErrorCode::SettingMissing,
            1,
            "switchboard setup: HOME is not set",
            json_flag,
            out,
            err,
        );
    };
    let appdata = std::env::var_os("APPDATA").map(PathBuf::from);
    let exe = match exe_override {
        Some(e) => e,
        None => match std::env::current_exe() {
            Ok(p) => p.display().to_string(),
            Err(e) => {
                return emit_error(
                    ErrorCode::File,
                    1,
                    &format!("switchboard setup: current_exe: {e}"),
                    json_flag,
                    out,
                    err,
                );
            }
        },
    };

    let plans = match plan_setup(current_os(), &home, appdata.as_deref(), &exe, client) {
        Ok(p) => p,
        Err(msg) => {
            let (code, exit) = if msg.starts_with("unknown client") {
                (ErrorCode::Usage, 2)
            } else {
                (ErrorCode::File, 1)
            };
            return emit_error(
                code,
                exit,
                &format!("switchboard setup: {msg}"),
                json_flag,
                out,
                err,
            );
        }
    };

    if !dry_run {
        if let Err(msg) = apply_plan(&plans, &exe) {
            return emit_error(
                ErrorCode::File,
                1,
                &format!("switchboard setup: {msg}"),
                json_flag,
                out,
                err,
            );
        }
    }

    if json_flag {
        let _ = writeln!(
            out,
            "{}",
            serde_json::to_string_pretty(&json!({
                "dry_run": dry_run,
                "exe": exe,
                "clients": plans,
            }))
            .unwrap_or_default()
        );
    } else {
        for p in &plans {
            let status = if !p.changed {
                "unchanged"
            } else if dry_run {
                "planned"
            } else {
                "updated"
            };
            let _ = writeln!(out, "{}: {} ({})", p.client, status, p.path.display());
            if !p.diff.is_empty() {
                let _ = write!(out, "{}", p.diff);
            }
        }
    }
    ExitCode::SUCCESS
}

fn doctor_cli(
    rest: &[&str],
    json_flag: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> ExitCode {
    let mut exe_override: Option<PathBuf> = None;
    let mut i = 0;
    while i < rest.len() {
        match rest[i] {
            "--exe" => {
                let Some(val) = rest.get(i + 1).copied().filter(|v| !v.starts_with("--")) else {
                    return emit_error(
                        ErrorCode::Usage,
                        2,
                        "switchboard doctor: --exe needs a value",
                        json_flag,
                        out,
                        err,
                    );
                };
                exe_override = Some(PathBuf::from(val));
                i += 2;
            }
            other => {
                return emit_error(
                    ErrorCode::Usage,
                    2,
                    &format!("switchboard doctor: unexpected argument `{other}`"),
                    json_flag,
                    out,
                    err,
                );
            }
        }
    }

    let exe = match exe_override {
        Some(p) => p,
        None => match std::env::current_exe() {
            Ok(p) => p,
            Err(e) => {
                return emit_error(
                    ErrorCode::File,
                    1,
                    &format!("switchboard doctor: current_exe: {e}"),
                    json_flag,
                    out,
                    err,
                );
            }
        },
    };

    let report = run_doctor(&exe);
    if json_flag {
        let _ = writeln!(
            out,
            "{}",
            serde_json::to_string_pretty(&report).unwrap_or_default()
        );
    } else if report.ok {
        let _ = writeln!(
            out,
            "doctor: ok (protocol {}, {} tools)",
            report.protocol_version.as_deref().unwrap_or("unknown"),
            report.tools.len()
        );
    } else {
        let _ = writeln!(
            err,
            "switchboard doctor: step `{}` failed: {}",
            report.failed_step.as_deref().unwrap_or("unknown"),
            report.error.as_deref().unwrap_or("failed")
        );
    }
    if report.ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}
