//! CLI faces for `switchboard plugins` (`validate` and `list`).

use std::fs;
use std::path::Path;
use std::process::ExitCode;

use serde_json::{json, Value};
use switchboard_core::error::{ErrorBody, ErrorCode};
use switchboard_core::plugins::{validate_manifest, PluginManifest, PluginRegistry};
use switchboard_core::rules::Role;

fn usage_error(json_mode: bool, msg: &str) -> ExitCode {
    if json_mode {
        let body = ErrorBody::new(ErrorCode::Usage, msg.to_string());
        if let Ok(line) = serde_json::to_string(&body) {
            eprintln!("{line}");
        } else {
            eprintln!("switchboard plugins: {msg}");
        }
    } else {
        eprintln!("switchboard plugins: {msg}");
    }
    ExitCode::from(2)
}

fn failure(json_mode: bool, sub: &str, msg: &str) -> ExitCode {
    if json_mode {
        println!("{}", json!({ "ok": false, "error": msg }));
    } else {
        eprintln!("switchboard plugins {sub}: {msg}");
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

fn validate_prefix_flags(
    prefix: &[String],
    json_mode: &mut bool,
    role_raw: &mut Option<String>,
) -> Result<(), String> {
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
            *role_raw = Some(val.clone());
            i += 2;
        } else if let Some(val) = arg.strip_prefix("--role=") {
            if val.trim().is_empty() {
                return Err("missing value for --role".to_string());
            }
            *role_raw = Some(val.to_string());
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
    let cmd_idx = find_command_index(argv, "plugins")?;
    let mut role_raw = None;
    if let Err(msg) = validate_prefix_flags(&argv[..cmd_idx], &mut json_mode, &mut role_raw) {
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
        if let Err(msg) = validate_prefix_flags(after, &mut json_mode, &mut role_raw) {
            return Some(usage_error(json_mode, &msg));
        }
        return Some(usage_error(
            json_mode,
            "missing subcommand (expected 'validate' or 'list')",
        ));
    };
    if let Err(msg) = validate_prefix_flags(&after[..rel_sub], &mut json_mode, &mut role_raw) {
        return Some(usage_error(json_mode, &msg));
    }

    let sub = after[rel_sub].as_str();
    let rest = &after[rel_sub + 1..];
    match sub {
        "validate" => Some(cmd_validate(rest, json_mode, role_raw)),
        "list" => Some(cmd_list(rest, json_mode, role_raw)),
        other => Some(usage_error(
            json_mode,
            &format!("unknown subcommand '{other}'"),
        )),
    }
}

fn cmd_validate(args: &[String], mut json_mode: bool, mut role_raw: Option<String>) -> ExitCode {
    let (mut manifest_path, mut i) = (None, 0usize);
    while i < args.len() {
        let arg = args[i].as_str();
        match arg {
            "--json" => {
                json_mode = true;
                i += 1;
            }
            "--role" => {
                let Some(val) = args.get(i + 1).filter(|v| !v.starts_with('-')) else {
                    return usage_error(json_mode, "missing value for --role");
                };
                role_raw = Some(val.clone());
                i += 2;
            }
            _ if arg.starts_with("--role=") => {
                let val = &arg["--role=".len()..];
                if val.trim().is_empty() {
                    return usage_error(json_mode, "missing value for --role");
                }
                role_raw = Some(val.to_string());
                i += 1;
            }
            "--manifest" => {
                let Some(val) = args.get(i + 1).filter(|v| !v.starts_with('-')) else {
                    return usage_error(json_mode, "missing value for --manifest");
                };
                if manifest_path.is_some() {
                    return usage_error(json_mode, "manifest path specified more than once");
                }
                manifest_path = Some(val.clone());
                i += 2;
            }
            _ if arg.starts_with("--manifest=") => {
                if manifest_path.is_some() {
                    return usage_error(json_mode, "manifest path specified more than once");
                }
                let val = &arg["--manifest=".len()..];
                if val.trim().is_empty() {
                    return usage_error(json_mode, "missing value for --manifest");
                }
                manifest_path = Some(val.to_string());
                i += 1;
            }
            _ if arg.starts_with('-') => {
                return usage_error(json_mode, &format!("unknown flag '{arg}'"))
            }
            _ => {
                if manifest_path.is_some() {
                    return usage_error(
                        json_mode,
                        &format!("unexpected positional argument '{arg}'"),
                    );
                }
                manifest_path = Some(arg.to_string());
                i += 1;
            }
        }
    }

    if let Some(raw) = role_raw.as_deref() {
        if Role::parse(raw).is_none() {
            return usage_error(json_mode, &format!("unknown role '{raw}'"));
        }
    }

    let Some(path) = manifest_path else {
        return usage_error(json_mode, "missing manifest path");
    };
    let raw = match fs::read_to_string(&path) {
        Ok(c) => c,
        Err(e) => {
            return failure(
                json_mode,
                "validate",
                &format!("failed to read '{path}': {e}"),
            )
        }
    };
    let manifest: PluginManifest = match serde_json::from_str(&raw) {
        Ok(m) => m,
        Err(e) => {
            return failure(
                json_mode,
                "validate",
                &format!("invalid manifest JSON: {e}"),
            )
        }
    };
    if let Err(e) = validate_manifest(&manifest) {
        return failure(json_mode, "validate", &e.to_string());
    }

    if json_mode {
        println!(
            "{}",
            json!({
                "ok": true,
                "id": manifest.id,
                "version": manifest.version,
                "views": manifest.views.len(),
                "commands": manifest.commands.len(),
                "mcp_tools": manifest.mcp_tools.len(),
            })
        );
    } else {
        println!(
            "plugin {}@{}: ok ({} views, {} commands, {} mcp tools)",
            manifest.id,
            manifest.version,
            manifest.views.len(),
            manifest.commands.len(),
            manifest.mcp_tools.len()
        );
    }
    ExitCode::SUCCESS
}

fn cmd_list(args: &[String], mut json_mode: bool, mut role_raw: Option<String>) -> ExitCode {
    let (mut plugins_dir, mut in_worktree, mut i) = (None, false, 0usize);
    while i < args.len() {
        let arg = args[i].as_str();
        match arg {
            "--json" => {
                json_mode = true;
                i += 1;
            }
            "--in-worktree" => {
                in_worktree = true;
                i += 1;
            }
            "--role" => {
                let Some(val) = args.get(i + 1).filter(|v| !v.starts_with('-')) else {
                    return usage_error(json_mode, "missing value for --role");
                };
                role_raw = Some(val.clone());
                i += 2;
            }
            _ if arg.starts_with("--role=") => {
                let val = &arg["--role=".len()..];
                if val.trim().is_empty() {
                    return usage_error(json_mode, "missing value for --role");
                }
                role_raw = Some(val.to_string());
                i += 1;
            }
            "--dir" => {
                let Some(val) = args.get(i + 1).filter(|v| !v.starts_with('-')) else {
                    return usage_error(json_mode, "missing value for --dir");
                };
                if plugins_dir.is_some() {
                    return usage_error(json_mode, "plugins directory specified more than once");
                }
                plugins_dir = Some(val.clone());
                i += 2;
            }
            _ if arg.starts_with("--dir=") => {
                if plugins_dir.is_some() {
                    return usage_error(json_mode, "plugins directory specified more than once");
                }
                let val = &arg["--dir=".len()..];
                if val.trim().is_empty() {
                    return usage_error(json_mode, "missing value for --dir");
                }
                plugins_dir = Some(val.to_string());
                i += 1;
            }
            _ if arg.starts_with('-') => {
                return usage_error(json_mode, &format!("unknown flag '{arg}'"))
            }
            _ => {
                if plugins_dir.is_some() {
                    return usage_error(
                        json_mode,
                        &format!("unexpected positional argument '{arg}'"),
                    );
                }
                plugins_dir = Some(arg.to_string());
                i += 1;
            }
        }
    }

    let Some(dir) = plugins_dir else {
        return usage_error(json_mode, "missing plugins directory");
    };
    let parsed_role = match role_raw.as_deref() {
        Some(raw) => match Role::parse(raw) {
            Some(r) => Some(r),
            None => return usage_error(json_mode, &format!("unknown role '{raw}'")),
        },
        None => None,
    };

    let (registry, warnings) = match PluginRegistry::discover(Path::new(&dir)) {
        Ok(res) => res,
        Err(e) => return failure(json_mode, "list", &e.to_string()),
    };
    let plugins: Vec<&PluginManifest> = registry.plugins().iter().collect();
    let views = registry.views();
    let visible_mcp_tools = registry.visible_mcp_tools(parsed_role.as_ref(), in_worktree);

    if json_mode {
        let warning_values: Vec<Value> = warnings
            .iter()
            .map(|(p, r)| json!({ "path": p, "reason": r }))
            .collect();
        println!(
            "{}",
            json!({
                "plugins": plugins,
                "views": views,
                "visible_mcp_tools": visible_mcp_tools,
                "warnings": warning_values,
            })
        );
    } else {
        for p in &plugins {
            println!("plugin {}@{} ({})", p.id, p.version, p.title);
        }
        for v in &views {
            println!("view {}: {}", v.id, v.title);
        }
        for t in &visible_mcp_tools {
            println!("mcp {}: {}", t.name, t.description);
        }
        for (p, r) in &warnings {
            println!("warning {p}: {r}");
        }
    }
    ExitCode::SUCCESS
}
