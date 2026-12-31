use std::fs;
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::json;
use switchboard_core::fleet_native::actions::{
    load_native_actions_from_root, parse_live_context_windows, parse_native_actions,
    DEFAULT_CONTEXT_WINDOW_TOKENS, MAX_CONTEXT_WINDOW_TOKENS,
};
use switchboard_core::CoreError;

static SEQ: AtomicU64 = AtomicU64::new(0);

fn minimal_actions(first: Vec<&str>) -> serde_json::Value {
    json!({
        "code-fix": {
            "label": "Fix code",
            "request": true,
            "needs": ["code"],
            "first": first,
            "claudeapi": true,
            "ok": {
                "qwen": true,
                "claude": "sonnet",
                "codex": { "model": "gpt-5-codex" }
            }
        }
    })
}

#[test]
fn resolves_alias_models_and_live_context_windows() {
    let actions = minimal_actions(vec!["qwen", "codex", "claudeapi"]);
    let config = json!({
        "claudeapi_models": { "sonnet": "claude-sonnet-4-5" },
        "machines": {
            "strix-halo": {
                "qwen_model": "qwen3-coder-30b",
                "qwen_context_window": 131072
            },
            "desktop-3090ti": {
                "qwen_model": "qwen3-coder-14b",
                "context_window": 65536
            }
        },
        "context_windows": {
            "default": 49152,
            "services": {
                "codex": 200000,
                "claudeapi": 200000
            }
        }
    });

    let bundle = parse_native_actions(&actions, &config, Some("Z13")).expect("valid bundle");
    assert_eq!(bundle.canonical_machine.as_deref(), Some("strix-halo"));
    assert_eq!(bundle.fleet_models.qwen.as_deref(), Some("qwen3-coder-30b"));
    let models = &bundle.abilities.models["code-fix"];
    assert_eq!(
        models.get("qwen").map(String::as_str),
        Some("qwen3-coder-30b")
    );
    assert_eq!(
        models.get("claudeapi").map(String::as_str),
        Some("claude-sonnet-4-5")
    );
    assert_eq!(bundle.windows.window_for("qwen", Some("Z13")), 131_072);
    assert_eq!(bundle.windows.window_for("qwen", Some("hyperion")), 65_536);
    assert_eq!(
        bundle.windows.window_for("qwen", Some("unknown-box")),
        49_152
    );
    assert_eq!(bundle.windows.window_for("codex", Some("Z13")), 200_000);
    assert_eq!(bundle.windows.window_for("gemini", None), 49_152);
}

#[test]
fn empty_config_uses_default_context_window() {
    let windows = parse_live_context_windows(&json!({})).expect("default windows");
    assert_eq!(windows.default_window, DEFAULT_CONTEXT_WINDOW_TOKENS);
    assert_eq!(
        windows.window_for("qwen", Some("Z13")),
        DEFAULT_CONTEXT_WINDOW_TOKENS
    );
}

#[test]
fn refuses_duplicate_canonical_machine_aliases() {
    let bad_machines = json!({
        "machines": {
            "z13": { "qwen_model": "qwen-a" },
            "strix-halo": { "qwen_model": "qwen-b" }
        }
    });
    assert!(matches!(
        parse_live_context_windows(&bad_machines),
        Err(CoreError::Refused(_))
    ));

    let bad_cw = json!({
        "context_windows": {
            "machines": {
                "hyperion": 65536,
                "desktop-3090ti": 65536
            }
        }
    });
    assert!(matches!(
        parse_live_context_windows(&bad_cw),
        Err(CoreError::Refused(_))
    ));
}

#[test]
fn refuses_zero_negative_float_or_oversized_windows() {
    for bad in [
        json!({ "context_windows": { "default": 0 } }),
        json!({ "context_windows": { "default": -1024 } }),
        json!({ "context_windows": { "default": 32768.5 } }),
        json!({ "context_windows": { "default": "32768" } }),
        json!({ "context_windows": { "default": MAX_CONTEXT_WINDOW_TOKENS + 1 } }),
    ] {
        assert!(
            parse_live_context_windows(&bad).is_err(),
            "must reject {bad}"
        );
    }
}

#[test]
fn refuses_conflicting_machine_window_fields() {
    let cfg = json!({
        "machines": {
            "strix-halo": {
                "qwen_context_window": 131072,
                "context_window": 65536
            }
        }
    });
    assert!(matches!(
        parse_live_context_windows(&cfg),
        Err(CoreError::Refused(_))
    ));
}

#[test]
fn refuses_unknown_or_duplicate_services_in_first() {
    let unknown = minimal_actions(vec!["qwen", "mystery-llm"]);
    assert!(matches!(
        parse_native_actions(&unknown, &json!({}), None),
        Err(CoreError::Refused(_))
    ));

    let dup = minimal_actions(vec!["qwen", "qwen"]);
    assert!(matches!(
        parse_native_actions(&dup, &json!({}), None),
        Err(CoreError::Refused(_))
    ));
}

#[test]
fn refuses_control_characters_in_machine_token() {
    let actions = minimal_actions(vec!["qwen"]);
    assert!(matches!(
        parse_native_actions(&actions, &json!({}), Some("z13\n")),
        Err(CoreError::Refused(_))
    ));
}

#[test]
fn loads_actions_and_optional_config_from_pipeline_root() {
    let id = SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("sb-native-actions-{}-{id}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let fleet_dir = dir.join("tools/fleet");
    fs::create_dir_all(&fleet_dir).expect("mkdir");
    fs::write(
        fleet_dir.join("actions.json"),
        serde_json::to_string(&minimal_actions(vec!["codex"])).unwrap(),
    )
    .expect("write actions");

    // Works when config.json is absent.
    let without_cfg =
        load_native_actions_from_root(&dir, Some("Z13")).expect("load without config");
    assert_eq!(without_cfg.fleet_models.qwen, None);
    assert_eq!(
        without_cfg.windows.default_window,
        DEFAULT_CONTEXT_WINDOW_TOKENS
    );

    // Picks up config.json once written.
    fs::write(
        fleet_dir.join("config.json"),
        serde_json::to_string(&json!({
            "machines": { "z13": { "qwen_model": "qwen-local", "qwen_context_window": 98304 } }
        }))
        .unwrap(),
    )
    .expect("write config");
    let with_cfg =
        load_native_actions_from_root(&dir, Some("strix-halo")).expect("load with config");
    assert_eq!(with_cfg.fleet_models.qwen.as_deref(), Some("qwen-local"));
    assert_eq!(with_cfg.windows.window_for("qwen", Some("Z13")), 98_304);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn carbon_refuses_empty_model_ids_and_unknown_ok_services() {
    let actions = minimal_actions(vec!["qwen"]);
    let empty_qwen = json!({
        "machines": { "strix-halo": { "qwen_model": "" } }
    });
    assert!(matches!(
        parse_native_actions(&actions, &empty_qwen, Some("Z13")),
        Err(CoreError::Refused(_))
    ));

    let empty_claudeapi = json!({
        "claudeapi_models": { "sonnet": "  " }
    });
    assert!(matches!(
        parse_native_actions(&actions, &empty_claudeapi, None),
        Err(CoreError::Refused(_))
    ));

    let bad_ok = json!({
        "code-fix": {
            "label": "Fix",
            "first": ["qwen"],
            "ok": { "unknown_svc": { "model": "x" } }
        }
    });
    assert!(matches!(
        parse_native_actions(&bad_ok, &json!({}), None),
        Err(CoreError::Refused(_))
    ));
}
