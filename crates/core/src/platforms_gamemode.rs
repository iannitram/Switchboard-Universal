//! SteamOS Game Mode vs Desktop Mode windowing advisor (`U1`) and `llama-swap`
//! resident memory-group budget planner (`U8`).
//!
//! Pure, deterministic functions only: never reads ambient `std::env`, never
//! spawns subprocesses, and never touches the filesystem.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::CoreError;

/// Default headroom reserved above the `llama-swap` resident group in MiB.
pub const DEFAULT_MIN_HEADROOM_MIB: u64 = 2_048;

/// Display session classification used to pick windowing and tray defaults (`U1`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DisplaySessionKind {
    SteamGameMode,
    DesktopWayland,
    DesktopX11,
    Headless,
}

/// Recommended windowing and system-tray policy for a display session (`U1`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionWindowPolicy {
    pub session: DisplaySessionKind,
    pub is_steam_deck: bool,
    pub fullscreen_recommended: bool,
    pub system_tray_available: bool,
    pub compositor: String,
}

fn trimmed_env<'a>(env_vars: &'a BTreeMap<String, String>, key: &str) -> &'a str {
    env_vars.get(key).map(|v| v.trim()).unwrap_or("")
}

/// Classifies the active display session from an explicit environment snapshot.
#[must_use]
pub fn classify_display_session(env_vars: &BTreeMap<String, String>) -> SessionWindowPolicy {
    let steam_deck = trimmed_env(env_vars, "SteamDeck");
    let steam_deck_alt = trimmed_env(env_vars, "STEAM_DECK");
    let xdg_desktop = trimmed_env(env_vars, "XDG_CURRENT_DESKTOP");
    let xdg_session = trimmed_env(env_vars, "XDG_SESSION_TYPE");
    let gamescope_display = trimmed_env(env_vars, "GAMESCOPE_WAYLAND_DISPLAY");
    let wayland_display = trimmed_env(env_vars, "WAYLAND_DISPLAY");
    let x11_display = trimmed_env(env_vars, "DISPLAY");

    let is_steam_deck =
        steam_deck == "1" || steam_deck_alt == "1" || xdg_desktop.eq_ignore_ascii_case("steamos");

    if !gamescope_display.is_empty() || xdg_desktop.eq_ignore_ascii_case("gamescope") {
        SessionWindowPolicy {
            session: DisplaySessionKind::SteamGameMode,
            is_steam_deck,
            fullscreen_recommended: true,
            system_tray_available: false,
            compositor: "gamescope".to_string(),
        }
    } else if !wayland_display.is_empty() || xdg_session.eq_ignore_ascii_case("wayland") {
        SessionWindowPolicy {
            session: DisplaySessionKind::DesktopWayland,
            is_steam_deck,
            fullscreen_recommended: false,
            system_tray_available: true,
            compositor: "wayland".to_string(),
        }
    } else if !x11_display.is_empty() || xdg_session.eq_ignore_ascii_case("x11") {
        SessionWindowPolicy {
            session: DisplaySessionKind::DesktopX11,
            is_steam_deck,
            fullscreen_recommended: false,
            system_tray_available: true,
            compositor: "x11".to_string(),
        }
    } else {
        SessionWindowPolicy {
            session: DisplaySessionKind::Headless,
            is_steam_deck,
            fullscreen_recommended: false,
            system_tray_available: false,
            compositor: "none".to_string(),
        }
    }
}

/// Memory footprint descriptor for a `llama-swap` model candidate (`U8`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LlamaSwapCandidate {
    pub model_id: String,
    pub footprint_mib: u64,
    pub context_kv_mib: u64,
}

/// Result of planning a persistent co-resident `llama-swap` group (`U8`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResidentGroupPlan {
    pub fits_co_resident: bool,
    pub chosen_labeller: Option<String>,
    pub primary_total_mib: u64,
    pub labeller_total_mib: u64,
    pub remaining_headroom_mib: u64,
    pub swap_group_mode: String,
}

const MODE_CO_RESIDENT: &str = "persistent-co-resident";
const MODE_RULES_FALLBACK: &str = "primary-only-rules-fallback";

fn validate_candidate(candidate: &LlamaSwapCandidate, label: &str) -> Result<u64, CoreError> {
    let id = candidate.model_id.trim();
    if id.is_empty() || id.chars().any(char::is_control) {
        return Err(CoreError::Refused(format!(
            "{label}.model_id must be non-empty without control characters"
        )));
    }
    if candidate.footprint_mib == 0 {
        return Err(CoreError::Refused(format!(
            "{label}.footprint_mib for '{id}' must be greater than zero"
        )));
    }
    candidate
        .footprint_mib
        .checked_add(candidate.context_kv_mib)
        .ok_or_else(|| {
            CoreError::Refused(format!("{label} memory total for '{id}' overflows u64 MiB"))
        })
}

/// Plans whether a small labeller model (`0.8B`–`4B`) can stay persistently
/// co-resident alongside the primary model (`27B`/`35B`) without swapping (`U8`).
///
/// Selects the highest-capacity labeller (`footprint_mib`) that fits within
/// `total_pool_mib - min_headroom_mib - primary_total_mib`, tie-breaking
/// deterministically by smallest `context_kv_mib` and then lexicographic `model_id`.
///
/// # Errors
/// Returns [`CoreError::Refused`] if `total_pool_mib == 0`, if any model id is
/// empty/whitespace or contains control characters, if any `footprint_mib == 0`,
/// or if any memory sum overflows `u64`.
pub fn plan_llama_swap_resident_group(
    total_pool_mib: u64,
    min_headroom_mib: u64,
    primary: &LlamaSwapCandidate,
    labellers: &[LlamaSwapCandidate],
) -> Result<ResidentGroupPlan, CoreError> {
    if total_pool_mib == 0 {
        return Err(CoreError::Refused(
            "total_pool_mib must be greater than zero".to_string(),
        ));
    }

    let primary_total_mib = validate_candidate(primary, "primary")?;
    let primary_with_headroom = primary_total_mib
        .checked_add(min_headroom_mib)
        .ok_or_else(|| CoreError::Refused("primary + min_headroom_mib overflows u64".into()))?;

    let mut seen_ids = std::collections::BTreeSet::new();
    seen_ids.insert(primary.model_id.trim());
    let mut validated = Vec::with_capacity(labellers.len());
    for (idx, cand) in labellers.iter().enumerate() {
        let total = validate_candidate(cand, &format!("labellers[{idx}]"))?;
        let trimmed_id = cand.model_id.trim();
        if !seen_ids.insert(trimmed_id) {
            return Err(CoreError::Refused(format!(
                "duplicate model_id '{trimmed_id}' in labellers[{idx}]"
            )));
        }
        validated.push((cand, total));
    }

    if primary_with_headroom > total_pool_mib {
        return Ok(ResidentGroupPlan {
            fits_co_resident: false,
            chosen_labeller: None,
            primary_total_mib,
            labeller_total_mib: 0,
            remaining_headroom_mib: total_pool_mib.saturating_sub(primary_total_mib),
            swap_group_mode: MODE_RULES_FALLBACK.to_string(),
        });
    }

    let mut best: Option<(&LlamaSwapCandidate, u64)> = None;
    for (cand, cand_total) in validated {
        let required = primary_with_headroom
            .checked_add(cand_total)
            .ok_or_else(|| {
                CoreError::Refused(format!(
                    "combined memory for '{}' overflows u64",
                    cand.model_id.trim()
                ))
            })?;
        if required <= total_pool_mib {
            let take = match best {
                None => true,
                Some((prev, _)) => {
                    cand.footprint_mib > prev.footprint_mib
                        || (cand.footprint_mib == prev.footprint_mib
                            && cand.context_kv_mib < prev.context_kv_mib)
                        || (cand.footprint_mib == prev.footprint_mib
                            && cand.context_kv_mib == prev.context_kv_mib
                            && cand.model_id.trim() < prev.model_id.trim())
                }
            };
            if take {
                best = Some((cand, cand_total));
            }
        }
    }

    if let Some((chosen, labeller_total_mib)) = best {
        let used = primary_total_mib.saturating_add(labeller_total_mib);
        Ok(ResidentGroupPlan {
            fits_co_resident: true,
            chosen_labeller: Some(chosen.model_id.trim().to_string()),
            primary_total_mib,
            labeller_total_mib,
            remaining_headroom_mib: total_pool_mib.saturating_sub(used),
            swap_group_mode: MODE_CO_RESIDENT.to_string(),
        })
    } else {
        Ok(ResidentGroupPlan {
            fits_co_resident: false,
            chosen_labeller: None,
            primary_total_mib,
            labeller_total_mib: 0,
            remaining_headroom_mib: total_pool_mib.saturating_sub(primary_total_mib),
            swap_group_mode: MODE_RULES_FALLBACK.to_string(),
        })
    }
}
