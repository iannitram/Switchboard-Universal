use std::fs;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::json;
use switchboard_core::plugins::{
    validate_manifest, PluginCommandSpec, PluginEffect, PluginManifest, PluginMcpToolSpec,
    PluginRegistry, PluginViewSpec,
};
use switchboard_core::rules::Role;
use switchboard_core::CoreError;

fn make_temp_dir(label: &str) -> std::path::PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock after epoch")
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("switchboard-plugins-{label}-{nanos}"));
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

#[test]
fn validate_manifest_rejects_core_view_and_command_collisions() {
    let view_collision = PluginManifest {
        id: "demo-view".to_string(),
        version: "0.1.0".to_string(),
        title: "Demo".to_string(),
        views: vec![PluginViewSpec {
            id: "sky".to_string(),
            title: "Custom Sky".to_string(),
            entry_html: "ui/index.html".to_string(),
        }],
        commands: vec![],
        mcp_tools: vec![],
    };
    assert!(matches!(
        validate_manifest(&view_collision),
        Err(CoreError::Refused(_))
    ));

    let title_collision = PluginManifest {
        id: "demo-view-2".to_string(),
        version: "0.1.0".to_string(),
        title: "Demo".to_string(),
        views: vec![PluginViewSpec {
            id: "custom-waiting".to_string(),
            title: "Waiting on you".to_string(),
            entry_html: "ui/index.html".to_string(),
        }],
        commands: vec![],
        mcp_tools: vec![],
    };
    assert!(matches!(
        validate_manifest(&title_collision),
        Err(CoreError::Refused(_))
    ));

    let cmd_collision = PluginManifest {
        id: "demo-cmd".to_string(),
        version: "0.1.0".to_string(),
        title: "Demo".to_string(),
        views: vec![],
        commands: vec![PluginCommandSpec {
            name: "merge".to_string(),
            description: "Shadow core merge".to_string(),
            effects: vec![PluginEffect::WriteGithub],
            roles: vec!["project-manager".to_string()],
        }],
        mcp_tools: vec![],
    };
    assert!(matches!(
        validate_manifest(&cmd_collision),
        Err(CoreError::Refused(_))
    ));
}

#[test]
fn validate_manifest_rejects_path_traversal_and_schemes() {
    let bad_paths = [
        "../secret.html",
        "/etc/passwd",
        "ui\\index.html",
        "javascript:alert(1)",
        "https://example.com/plugin.html",
        ".",
        "ui/",
        "%2e%2e/secret.html",
        "ui/index.html?x=1",
    ];

    for bad in bad_paths {
        let manifest = PluginManifest {
            id: "demo-path".to_string(),
            version: "0.1.0".to_string(),
            title: "Demo".to_string(),
            views: vec![PluginViewSpec {
                id: "panel".to_string(),
                title: "Panel".to_string(),
                entry_html: bad.to_string(),
            }],
            commands: vec![],
            mcp_tools: vec![],
        };
        assert!(
            matches!(validate_manifest(&manifest), Err(CoreError::Refused(_))),
            "expected refusal for entry_html={bad}"
        );
    }
}

#[test]
fn validate_manifest_rejects_write_mcp_tool_without_role() {
    let manifest = PluginManifest {
        id: "unsafe-writer".to_string(),
        version: "0.1.0".to_string(),
        title: "Unsafe".to_string(),
        views: vec![],
        commands: vec![],
        mcp_tools: vec![PluginMcpToolSpec {
            name: "plugin_write_local".to_string(),
            description: "Writes without a role".to_string(),
            effects: vec![PluginEffect::WriteLocal],
            roles: vec![],
            input_schema: json!({"type": "object"}),
        }],
    };
    assert!(matches!(
        validate_manifest(&manifest),
        Err(CoreError::Refused(_))
    ));
}

#[test]
fn visible_mcp_tools_enforces_role_and_job_worktree_guards() {
    let mut registry = PluginRegistry::default();
    registry
        .register(PluginManifest {
            id: "demo-plugin".to_string(),
            version: "1.0.0".to_string(),
            title: "Demo".to_string(),
            views: vec![],
            commands: vec![],
            mcp_tools: vec![
                PluginMcpToolSpec {
                    name: "plugin_read_info".to_string(),
                    description: "Read-only info".to_string(),
                    effects: vec![PluginEffect::Read],
                    roles: vec![],
                    input_schema: json!({"type": "object"}),
                },
                PluginMcpToolSpec {
                    name: "plugin_pm_write".to_string(),
                    description: "PM write".to_string(),
                    effects: vec![PluginEffect::WriteGithub],
                    roles: vec!["project-manager".to_string()],
                    input_schema: json!({"type": "object"}),
                },
            ],
        })
        .expect("valid manifest");

    let no_role: Vec<&str> = registry
        .visible_mcp_tools(None, false)
        .into_iter()
        .map(|t| t.name.as_str())
        .collect();
    assert_eq!(no_role, vec!["plugin_read_info"]);

    let pm_outside: Vec<&str> = registry
        .visible_mcp_tools(Some(&Role::ProjectManager), false)
        .into_iter()
        .map(|t| t.name.as_str())
        .collect();
    assert_eq!(pm_outside, vec!["plugin_read_info", "plugin_pm_write"]);

    let pm_in_worktree: Vec<&str> = registry
        .visible_mcp_tools(Some(&Role::ProjectManager), true)
        .into_iter()
        .map(|t| t.name.as_str())
        .collect();
    assert_eq!(pm_in_worktree, vec!["plugin_read_info"]);
}

#[test]
fn register_rejects_cross_plugin_duplicate_tool() {
    let mut registry = PluginRegistry::default();
    let make = |id: &str| PluginManifest {
        id: id.to_string(),
        version: "0.1.0".to_string(),
        title: id.to_string(),
        views: vec![],
        commands: vec![],
        mcp_tools: vec![PluginMcpToolSpec {
            name: "shared_plugin_tool".to_string(),
            description: "Tool".to_string(),
            effects: vec![PluginEffect::Read],
            roles: vec![],
            input_schema: json!({"type": "object"}),
        }],
    };
    registry.register(make("alpha")).expect("first succeeds");
    assert!(matches!(
        registry.register(make("beta")),
        Err(CoreError::Refused(_))
    ));
}

#[test]
fn discover_isolates_invalid_manifests_while_loading_valid_ones() {
    let root = make_temp_dir("discover");
    let good_dir = root.join("01-good");
    let bad_dir = root.join("02-bad");
    fs::create_dir_all(&good_dir).expect("create good dir");
    fs::create_dir_all(&bad_dir).expect("create bad dir");

    let good_manifest = json!({
        "id": "telemetry-panel",
        "version": "1.0.0",
        "title": "Telemetry Panel",
        "views": [
            {
                "id": "telemetry",
                "title": "Telemetry",
                "entry_html": "ui/index.html"
            }
        ],
        "commands": [],
        "mcp_tools": []
    });
    fs::write(
        good_dir.join("plugin.json"),
        serde_json::to_string_pretty(&good_manifest).unwrap(),
    )
    .unwrap();
    fs::write(bad_dir.join("plugin.json"), "{ invalid json").unwrap();

    let (registry, warnings) = PluginRegistry::discover(&root).expect("discover succeeds");
    assert_eq!(registry.plugins().len(), 1);
    assert_eq!(registry.views().len(), 1);
    assert_eq!(registry.views()[0].id, "telemetry");
    assert_eq!(warnings.len(), 1);

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn network_tool_requires_role_and_worktree_keeps_role_scoped_pure_reads() {
    let bad_net = PluginManifest {
        id: "net-no-role".to_string(),
        version: "0.1.0".to_string(),
        title: "Net".to_string(),
        views: vec![],
        commands: vec![],
        mcp_tools: vec![PluginMcpToolSpec {
            name: "plugin_net".to_string(),
            description: "Network without role".to_string(),
            effects: vec![PluginEffect::Network],
            roles: vec![],
            input_schema: json!({"type": "object"}),
        }],
    };
    assert!(matches!(
        validate_manifest(&bad_net),
        Err(CoreError::Refused(_))
    ));

    let mut reg = PluginRegistry::default();
    reg.register(PluginManifest {
        id: "role-reads".to_string(),
        version: "0.1.0".to_string(),
        title: "Role Reads".to_string(),
        views: vec![],
        commands: vec![],
        mcp_tools: vec![
            PluginMcpToolSpec {
                name: "sat_read_diag".to_string(),
                description: "Satellite read".to_string(),
                effects: vec![PluginEffect::Read],
                roles: vec!["satellite".to_string()],
                input_schema: json!({"type": "object"}),
            },
            PluginMcpToolSpec {
                name: "sat_net_ping".to_string(),
                description: "Satellite network".to_string(),
                effects: vec![PluginEffect::Network],
                roles: vec!["satellite".to_string()],
                input_schema: json!({"type": "object"}),
            },
        ],
    })
    .expect("valid manifest");

    let in_wt: Vec<&str> = reg
        .visible_mcp_tools(Some(&Role::Satellite), true)
        .into_iter()
        .map(|t| t.name.as_str())
        .collect();
    assert_eq!(in_wt, vec!["sat_read_diag"]);
}
