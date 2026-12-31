//! Pure-Rust native fleet actions and live context-window resolver (`U12`, `feature: fleet-rust`).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::abilities::{canon_machine, AbilitiesIndex, FleetModels};
use crate::CoreError;

pub const KNOWN_SERVICES: &[&str] = &[
    "qwen",
    "gemini",
    "codex",
    "claude",
    "claudeapi",
    "jules",
    "opencode",
];

pub const DEFAULT_CONTEXT_WINDOW_TOKENS: u64 = 32_768;
pub const MAX_CONTEXT_WINDOW_TOKENS: u64 = 4_194_304;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiveContextWindows {
    pub default_window: u64,
    pub service_windows: BTreeMap<String, u64>,
    pub machine_windows: BTreeMap<String, u64>,
}

impl Default for LiveContextWindows {
    fn default() -> Self {
        Self {
            default_window: DEFAULT_CONTEXT_WINDOW_TOKENS,
            service_windows: BTreeMap::new(),
            machine_windows: BTreeMap::new(),
        }
    }
}

impl LiveContextWindows {
    #[must_use]
    pub fn window_for(&self, service: &str, machine: Option<&str>) -> u64 {
        if service == "qwen" {
            if let Some(raw_machine) = machine {
                let trimmed = raw_machine.trim();
                if !trimmed.is_empty() {
                    let canon = canon_machine(trimmed);
                    if let Some(&tokens) = self.machine_windows.get(&canon) {
                        return tokens;
                    }
                }
            }
        }
        self.service_windows
            .get(service)
            .copied()
            .unwrap_or(self.default_window)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NativeActionsBundle {
    pub abilities: AbilitiesIndex,
    pub fleet_models: FleetModels,
    pub windows: LiveContextWindows,
    pub canonical_machine: Option<String>,
}

fn has_control_chars(s: &str) -> bool {
    s.chars().any(char::is_control)
}

fn validate_key(key: &str, label: &str) -> Result<(), CoreError> {
    if key.trim().is_empty() || key != key.trim() || has_control_chars(key) {
        return Err(CoreError::Refused(format!(
            "{label} key must be non-empty without surrounding whitespace or control characters"
        )));
    }
    Ok(())
}

fn parse_window_value(val: &Value, label: &str) -> Result<u64, CoreError> {
    let tokens = val
        .as_u64()
        .ok_or_else(|| CoreError::Parse(format!("{label} must be a positive integer")))?;
    if tokens == 0 || tokens > MAX_CONTEXT_WINDOW_TOKENS {
        return Err(CoreError::Refused(format!(
            "{label} ({tokens}) must be within 1..={MAX_CONTEXT_WINDOW_TOKENS}"
        )));
    }
    Ok(tokens)
}

pub fn parse_live_context_windows(config_json: &Value) -> Result<LiveContextWindows, CoreError> {
    let root = config_json
        .as_object()
        .ok_or_else(|| CoreError::Parse("config.json must be a JSON object".to_string()))?;

    let mut default_window = DEFAULT_CONTEXT_WINDOW_TOKENS;
    let mut service_windows = BTreeMap::new();
    let mut machine_windows = BTreeMap::new();

    if let Some(machines_val) = root.get("machines") {
        let machines_obj = machines_val
            .as_object()
            .ok_or_else(|| CoreError::Parse("config.machines must be a JSON object".to_string()))?;

        let mut seen_canon: BTreeMap<String, String> = BTreeMap::new();
        for (raw_key, m_val) in machines_obj {
            validate_key(raw_key, "config.machines")?;
            let canon = canon_machine(raw_key);
            validate_key(&canon, "canonical machine")?;
            if let Some(prev) = seen_canon.insert(canon.clone(), raw_key.clone()) {
                return Err(CoreError::Refused(format!(
                    "duplicate canonical machine alias in config.machines: '{prev}' and '{raw_key}' both resolve to '{canon}'"
                )));
            }

            let m_obj = m_val.as_object().ok_or_else(|| {
                CoreError::Parse(format!("config.machines.{raw_key} must be a JSON object"))
            })?;

            let qwen_window = m_obj
                .get("qwen_context_window")
                .map(|v| {
                    parse_window_value(v, &format!("config.machines.{raw_key}.qwen_context_window"))
                })
                .transpose()?;
            let generic_window = m_obj
                .get("context_window")
                .map(|v| {
                    parse_window_value(v, &format!("config.machines.{raw_key}.context_window"))
                })
                .transpose()?;

            let chosen = match (qwen_window, generic_window) {
                (Some(q), Some(g)) if q != g => {
                    return Err(CoreError::Refused(format!(
                        "conflicting qwen_context_window ({q}) and context_window ({g}) for machine '{raw_key}'"
                    )));
                }
                (Some(q), _) => Some(q),
                (None, Some(g)) => Some(g),
                (None, None) => None,
            };

            if let Some(tokens) = chosen {
                machine_windows.insert(canon, tokens);
            }
        }
    }

    if let Some(cw_val) = root.get("context_windows") {
        let cw_obj = cw_val.as_object().ok_or_else(|| {
            CoreError::Parse("config.context_windows must be a JSON object".to_string())
        })?;

        if let Some(def_val) = cw_obj.get("default") {
            default_window = parse_window_value(def_val, "context_windows.default")?;
        }

        if let Some(services_val) = cw_obj.get("services") {
            let services_obj = services_val.as_object().ok_or_else(|| {
                CoreError::Parse(
                    "config.context_windows.services must be a JSON object".to_string(),
                )
            })?;
            for (svc, v) in services_obj {
                validate_key(svc, "context_windows.services")?;
                if !KNOWN_SERVICES.contains(&svc.as_str()) {
                    return Err(CoreError::Refused(format!(
                        "unknown service '{svc}' in context_windows.services"
                    )));
                }
                let tokens = parse_window_value(v, &format!("context_windows.services.{svc}"))?;
                service_windows.insert(svc.clone(), tokens);
            }
        }

        if let Some(cw_machines_val) = cw_obj.get("machines") {
            let cw_machines_obj = cw_machines_val.as_object().ok_or_else(|| {
                CoreError::Parse(
                    "config.context_windows.machines must be a JSON object".to_string(),
                )
            })?;
            let mut seen_cw_canon: BTreeMap<String, String> = BTreeMap::new();
            for (raw_key, v) in cw_machines_obj {
                validate_key(raw_key, "context_windows.machines")?;
                let canon = canon_machine(raw_key);
                validate_key(&canon, "canonical machine")?;
                if let Some(prev) = seen_cw_canon.insert(canon.clone(), raw_key.clone()) {
                    return Err(CoreError::Refused(format!(
                        "duplicate canonical machine alias in context_windows.machines: '{prev}' and '{raw_key}' both resolve to '{canon}'"
                    )));
                }
                let tokens = parse_window_value(v, &format!("context_windows.machines.{raw_key}"))?;
                machine_windows.insert(canon, tokens);
            }
        }
    }

    Ok(LiveContextWindows {
        default_window,
        service_windows,
        machine_windows,
    })
}

pub fn parse_native_actions(
    actions_json: &Value,
    config_json: &Value,
    machine: Option<&str>,
) -> Result<NativeActionsBundle, CoreError> {
    let windows = parse_live_context_windows(config_json)?;

    let canonical_machine = match machine {
        Some(raw) => {
            if has_control_chars(raw) {
                return Err(CoreError::Refused(
                    "machine token must not contain control characters".to_string(),
                ));
            }
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(canon_machine(trimmed))
            }
        }
        None => None,
    };

    let resolved_raw_machine = canonical_machine.as_deref().map(|canon| {
        config_json
            .get("machines")
            .and_then(Value::as_object)
            .and_then(|machines| {
                machines
                    .keys()
                    .find(|raw_key| canon_machine(raw_key) == canon)
                    .map(String::as_str)
            })
            .unwrap_or(canon)
    });

    if let Some(machines_obj) = config_json.get("machines").and_then(Value::as_object) {
        for (m_key, m_val) in machines_obj {
            if let Some(qm) = m_val.get("qwen_model") {
                if !qm.is_null() {
                    let s = qm.as_str().ok_or_else(|| {
                        CoreError::Parse(format!(
                            "config.machines.{m_key}.qwen_model must be a string"
                        ))
                    })?;
                    if s.trim().is_empty() || s != s.trim() || has_control_chars(s) {
                        return Err(CoreError::Refused(format!(
                            "config.machines.{m_key}.qwen_model must be non-empty without surrounding whitespace or control chars"
                        )));
                    }
                }
            }
        }
    }
    if let Some(capi_val) = config_json.get("claudeapi_models") {
        let capi_obj = capi_val.as_object().ok_or_else(|| {
            CoreError::Parse("config.claudeapi_models must be a JSON object".to_string())
        })?;
        for (tier, model_val) in capi_obj {
            validate_key(tier, "config.claudeapi_models")?;
            let m = model_val.as_str().ok_or_else(|| {
                CoreError::Parse(format!("config.claudeapi_models.{tier} must be a string"))
            })?;
            if m.trim().is_empty() || m != m.trim() || has_control_chars(m) {
                return Err(CoreError::Refused(format!(
                    "config.claudeapi_models.{tier} model must be non-empty without surrounding whitespace or control chars"
                )));
            }
        }
    }
    if let Some(actions_obj) = actions_json.as_object() {
        for (id, entry_val) in actions_obj {
            if let Some(ok_obj) = entry_val.get("ok").and_then(Value::as_object) {
                for svc in ok_obj.keys() {
                    if !KNOWN_SERVICES.contains(&svc.as_str()) {
                        return Err(CoreError::Refused(format!(
                            "ability '{id}' references unknown service '{svc}' in 'ok'"
                        )));
                    }
                }
            }
        }
    }

    let fleet_models = FleetModels::from_config(config_json, resolved_raw_machine);
    let abilities = AbilitiesIndex::from_json_with(actions_json, &fleet_models)?;

    for entry in &abilities.entries {
        let mut seen = BTreeSet::new();
        for svc in &entry.first {
            if svc.trim().is_empty() || svc != svc.trim() || has_control_chars(svc) {
                return Err(CoreError::Refused(format!(
                    "ability '{}' contains empty or invalid service in 'first'",
                    entry.id
                )));
            }
            if !KNOWN_SERVICES.contains(&svc.as_str()) {
                return Err(CoreError::Refused(format!(
                    "ability '{}' references unknown service '{svc}' in 'first'",
                    entry.id
                )));
            }
            if !seen.insert(svc.as_str()) {
                return Err(CoreError::Refused(format!(
                    "ability '{}' contains duplicate service '{svc}' in 'first'",
                    entry.id
                )));
            }
        }
    }

    Ok(NativeActionsBundle {
        abilities,
        fleet_models,
        windows,
        canonical_machine,
    })
}

pub fn load_native_actions_from_root(
    pipeline_root: &Path,
    machine: Option<&str>,
) -> Result<NativeActionsBundle, CoreError> {
    let fleet_dir = pipeline_root.join("tools").join("fleet");
    let actions_path = fleet_dir.join("actions.json");
    let config_path = fleet_dir.join("config.json");

    let actions_raw = fs::read_to_string(&actions_path)
        .map_err(|e| CoreError::Io(format!("failed to read {}: {e}", actions_path.display())))?;
    let actions_json: Value = serde_json::from_str(&actions_raw).map_err(|e| {
        CoreError::Parse(format!("failed to parse {}: {e}", actions_path.display()))
    })?;

    let config_json: Value = match fs::read_to_string(&config_path) {
        Ok(raw) => serde_json::from_str(&raw).map_err(|e| {
            CoreError::Parse(format!("failed to parse {}: {e}", config_path.display()))
        })?,
        Err(e) if e.kind() == ErrorKind::NotFound => serde_json::json!({}),
        Err(e) => {
            return Err(CoreError::Io(format!(
                "failed to read {}: {e}",
                config_path.display()
            )));
        }
    };

    parse_native_actions(&actions_json, &config_json, machine)
}
