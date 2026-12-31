//! Declarative plugin manifest loader and sandboxed extension registry.
//!
//! Plugins can add views, commands, and MCP tools without modifying core, while
//! honoring core-shadowing guards, `CORE-3` effect declarations, `MCP-1`/`MCP-2`
//! role gates, and `MCP-3` job-worktree restrictions.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Component, Path};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::faces::REGISTRY;
use crate::rules::Role;
use crate::CoreError;

/// Built-in core view names that plugins may never shadow.
pub const CORE_VIEWS: &[&str] = &[
    "Sky",
    "Waiting on you",
    "Reports",
    "Budget",
    "Chat",
    "Loadout",
    "Settings",
];

/// Side-effect capability declared by a plugin command or MCP tool.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PluginEffect {
    Read,
    WriteLocal,
    WriteGithub,
    Network,
}

/// View declared by a plugin manifest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginViewSpec {
    pub id: String,
    pub title: String,
    pub entry_html: String,
}

/// Command declared by a plugin manifest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginCommandSpec {
    pub name: String,
    pub description: String,
    pub effects: Vec<PluginEffect>,
    #[serde(default)]
    pub roles: Vec<String>,
}

/// MCP tool declared by a plugin manifest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginMcpToolSpec {
    pub name: String,
    pub description: String,
    pub effects: Vec<PluginEffect>,
    #[serde(default)]
    pub roles: Vec<String>,
    pub input_schema: Value,
}

/// Declarative `plugin.json` manifest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginManifest {
    pub id: String,
    pub version: String,
    pub title: String,
    #[serde(default)]
    pub views: Vec<PluginViewSpec>,
    #[serde(default)]
    pub commands: Vec<PluginCommandSpec>,
    #[serde(default)]
    pub mcp_tools: Vec<PluginMcpToolSpec>,
}

fn is_valid_slug(value: &str) -> bool {
    !value.is_empty()
        && value
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

fn is_valid_role_slug(role: &str) -> bool {
    matches!(role, "project-manager" | "budget-manager" | "satellite")
}

fn role_slug(role: &Role) -> &'static str {
    match role {
        Role::ProjectManager => "project-manager",
        Role::BudgetManager => "budget-manager",
        Role::Satellite => "satellite",
    }
}

fn has_non_read_effect(effects: &[PluginEffect]) -> bool {
    effects
        .iter()
        .any(|effect| !matches!(effect, PluginEffect::Read))
}

fn is_pure_read(effects: &[PluginEffect]) -> bool {
    !effects.is_empty()
        && effects
            .iter()
            .all(|effect| matches!(effect, PluginEffect::Read))
}

fn is_read_only_role_free(tool: &PluginMcpToolSpec) -> bool {
    tool.effects == [PluginEffect::Read] && tool.roles.is_empty()
}

fn validate_entry_html(entry_html: &str) -> Result<(), CoreError> {
    let lower = entry_html.to_ascii_lowercase();
    if entry_html.trim().is_empty() {
        return Err(CoreError::Refused(
            "plugin view entry_html must not be empty".to_string(),
        ));
    }
    if entry_html.chars().any(char::is_control)
        || entry_html == "."
        || entry_html.starts_with('/')
        || entry_html.ends_with('/')
        || entry_html.contains('\\')
        || entry_html.contains(':')
        || entry_html.contains('?')
        || entry_html.contains('#')
        || lower.contains("%2e")
        || lower.contains("%2f")
        || lower.contains("%5c")
    {
        return Err(CoreError::Refused(format!(
            "plugin view entry_html must be a safe relative path: {entry_html}"
        )));
    }
    for component in Path::new(entry_html).components() {
        if matches!(
            component,
            Component::ParentDir | Component::RootDir | Component::Prefix(_)
        ) {
            return Err(CoreError::Refused(format!(
                "plugin view entry_html must not traverse directories: {entry_html}"
            )));
        }
    }
    Ok(())
}

/// Validates a plugin manifest against schema, path-safety, core-shadow, and
/// role/effect invariants.
pub fn validate_manifest(manifest: &PluginManifest) -> Result<(), CoreError> {
    if !is_valid_slug(&manifest.id) {
        return Err(CoreError::Refused(format!(
            "plugin id must match [a-z0-9-]+: {}",
            manifest.id
        )));
    }
    if manifest.version.trim().is_empty() {
        return Err(CoreError::Refused(
            "plugin version must not be empty".to_string(),
        ));
    }
    if manifest.title.trim().is_empty() {
        return Err(CoreError::Refused(
            "plugin title must not be empty".to_string(),
        ));
    }

    let mut view_ids = BTreeSet::new();
    let mut view_titles = BTreeSet::new();
    for view in &manifest.views {
        if !is_valid_slug(&view.id) {
            return Err(CoreError::Refused(format!(
                "plugin view id must match [a-z0-9-]+: {}",
                view.id
            )));
        }
        if view.title.trim().is_empty() {
            return Err(CoreError::Refused(
                "plugin view title must not be empty".to_string(),
            ));
        }
        validate_entry_html(&view.entry_html)?;

        let id_lower = view.id.to_ascii_lowercase();
        let title_lower = view.title.to_ascii_lowercase();
        if CORE_VIEWS.iter().any(|core| {
            core.eq_ignore_ascii_case(&view.id) || core.eq_ignore_ascii_case(&view.title)
        }) {
            return Err(CoreError::Refused(format!(
                "plugin view collides with core view: {} / {}",
                view.id, view.title
            )));
        }
        if !view_ids.insert(id_lower) {
            return Err(CoreError::Refused(format!(
                "duplicate plugin view id in manifest: {}",
                view.id
            )));
        }
        if !view_titles.insert(title_lower) {
            return Err(CoreError::Refused(format!(
                "duplicate plugin view title in manifest: {}",
                view.title
            )));
        }
    }

    let mut command_names = BTreeSet::new();
    for cmd in &manifest.commands {
        if cmd.name.trim().is_empty() {
            return Err(CoreError::Refused(
                "plugin command name must not be empty".to_string(),
            ));
        }
        if cmd.effects.is_empty() {
            return Err(CoreError::Refused(format!(
                "plugin command `{}` must declare at least one effect",
                cmd.name
            )));
        }
        for role in &cmd.roles {
            if !is_valid_role_slug(role) {
                return Err(CoreError::Refused(format!(
                    "plugin command `{}` declares unknown role `{role}`",
                    cmd.name
                )));
            }
        }
        if has_non_read_effect(&cmd.effects) && cmd.roles.is_empty() {
            return Err(CoreError::Refused(format!(
                "write plugin command `{}` must declare at least one role",
                cmd.name
            )));
        }
        if REGISTRY.iter().any(|row| {
            row.id.eq_ignore_ascii_case(&cmd.name)
                || row
                    .cli
                    .is_some_and(|cli| cli.eq_ignore_ascii_case(&cmd.name))
                || row
                    .tauri
                    .is_some_and(|tauri| tauri.eq_ignore_ascii_case(&cmd.name))
        }) {
            return Err(CoreError::Refused(format!(
                "plugin command collides with core command: {}",
                cmd.name
            )));
        }
        if !command_names.insert(cmd.name.to_ascii_lowercase()) {
            return Err(CoreError::Refused(format!(
                "duplicate plugin command in manifest: {}",
                cmd.name
            )));
        }
    }

    let mut tool_names = BTreeSet::new();
    for tool in &manifest.mcp_tools {
        if tool.name.trim().is_empty() {
            return Err(CoreError::Refused(
                "plugin MCP tool name must not be empty".to_string(),
            ));
        }
        if tool.effects.is_empty() {
            return Err(CoreError::Refused(format!(
                "plugin MCP tool `{}` must declare at least one effect",
                tool.name
            )));
        }
        if !tool.input_schema.is_object() {
            return Err(CoreError::Refused(format!(
                "plugin MCP tool `{}` input_schema must be a JSON object",
                tool.name
            )));
        }
        for role in &tool.roles {
            if !is_valid_role_slug(role) {
                return Err(CoreError::Refused(format!(
                    "plugin MCP tool `{}` declares unknown role `{role}`",
                    tool.name
                )));
            }
        }
        if has_non_read_effect(&tool.effects) && tool.roles.is_empty() {
            return Err(CoreError::Refused(format!(
                "write plugin MCP tool `{}` must declare at least one role",
                tool.name
            )));
        }
        if REGISTRY.iter().any(|row| {
            row.mcp
                .is_some_and(|mcp| mcp.eq_ignore_ascii_case(&tool.name))
        }) {
            return Err(CoreError::Refused(format!(
                "plugin MCP tool collides with core MCP tool: {}",
                tool.name
            )));
        }
        if !tool_names.insert(tool.name.to_ascii_lowercase()) {
            return Err(CoreError::Refused(format!(
                "duplicate plugin MCP tool in manifest: {}",
                tool.name
            )));
        }
    }

    Ok(())
}

/// In-memory registry of validated plugins with collision checks and MCP
/// visibility filtering.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PluginRegistry {
    plugins: Vec<PluginManifest>,
}

impl PluginRegistry {
    /// Validates and registers a plugin manifest, rejecting cross-plugin
    /// duplicates for plugin IDs, view IDs/titles, command names, and MCP tools.
    pub fn register(&mut self, manifest: PluginManifest) -> Result<(), CoreError> {
        validate_manifest(&manifest)?;

        if self
            .plugins
            .iter()
            .any(|existing| existing.id == manifest.id)
        {
            return Err(CoreError::Refused(format!(
                "duplicate plugin id: {}",
                manifest.id
            )));
        }

        for view in &manifest.views {
            if self.plugins.iter().any(|existing| {
                existing.views.iter().any(|other| {
                    other.id.eq_ignore_ascii_case(&view.id)
                        || other.title.eq_ignore_ascii_case(&view.title)
                })
            }) {
                return Err(CoreError::Refused(format!(
                    "duplicate plugin view across plugins: {} / {}",
                    view.id, view.title
                )));
            }
        }

        for cmd in &manifest.commands {
            if self.plugins.iter().any(|existing| {
                existing
                    .commands
                    .iter()
                    .any(|other| other.name.eq_ignore_ascii_case(&cmd.name))
            }) {
                return Err(CoreError::Refused(format!(
                    "duplicate plugin command across plugins: {}",
                    cmd.name
                )));
            }
        }

        for tool in &manifest.mcp_tools {
            if self.plugins.iter().any(|existing| {
                existing
                    .mcp_tools
                    .iter()
                    .any(|other| other.name.eq_ignore_ascii_case(&tool.name))
            }) {
                return Err(CoreError::Refused(format!(
                    "duplicate plugin MCP tool across plugins: {}",
                    tool.name
                )));
            }
        }

        self.plugins.push(manifest);
        Ok(())
    }

    /// Scans sorted `<plugins_dir>/<subdir>/plugin.json` manifests.
    ///
    /// Returns `(registry, warnings)` where invalid or conflicting manifests are
    /// reported as `(path, reason)` warnings without crashing healthy plugins.
    pub fn discover(plugins_dir: &Path) -> Result<(Self, Vec<(String, String)>), CoreError> {
        if !plugins_dir.exists() {
            return Ok((Self::default(), Vec::new()));
        }

        let mut entries = Vec::new();
        for entry in fs::read_dir(plugins_dir)
            .map_err(|err| CoreError::Io(format!("read plugins dir: {err}")))?
        {
            let entry =
                entry.map_err(|err| CoreError::Io(format!("read plugins dir entry: {err}")))?;
            entries.push(entry.path());
        }
        entries.sort();

        let mut registry = Self::default();
        let mut warnings = Vec::new();

        for path in entries {
            if !path.is_dir() {
                continue;
            }
            let manifest_path = path.join("plugin.json");
            if !manifest_path.is_file() {
                continue;
            }
            let display_path = manifest_path.display().to_string();
            let raw = match fs::read_to_string(&manifest_path) {
                Ok(text) => text,
                Err(err) => {
                    warnings.push((display_path, format!("failed to read manifest: {err}")));
                    continue;
                }
            };
            let manifest: PluginManifest = match serde_json::from_str(&raw) {
                Ok(parsed) => parsed,
                Err(err) => {
                    warnings.push((display_path, format!("invalid manifest JSON: {err}")));
                    continue;
                }
            };
            if let Err(err) = registry.register(manifest) {
                warnings.push((display_path, err.to_string()));
            }
        }

        Ok((registry, warnings))
    }

    /// Returns MCP tools visible for the given caller role and worktree context.
    ///
    /// Enforces `MCP-1` (no role -> read-only role-free only), `MCP-2` (role
    /// scoped write tools), and `MCP-3` (inside a job worktree -> read-only
    /// role-free only even if a role is passed).
    #[must_use]
    pub fn visible_mcp_tools(
        &self,
        role: Option<&Role>,
        in_job_worktree: bool,
    ) -> Vec<&PluginMcpToolSpec> {
        let mut visible = Vec::new();
        let slug = role.map(role_slug);

        for plugin in &self.plugins {
            for tool in &plugin.mcp_tools {
                if in_job_worktree && !is_pure_read(&tool.effects) {
                    continue;
                }
                if is_read_only_role_free(tool)
                    || slug.is_some_and(|active_slug| tool.roles.iter().any(|c| c == active_slug))
                {
                    visible.push(tool);
                }
            }
        }

        visible
    }

    /// Returns all registered plugin manifests.
    #[must_use]
    pub fn plugins(&self) -> &[PluginManifest] {
        &self.plugins
    }

    /// Returns all views across registered plugins.
    #[must_use]
    pub fn views(&self) -> Vec<&PluginViewSpec> {
        self.plugins
            .iter()
            .flat_map(|plugin| plugin.views.iter())
            .collect()
    }
}
