use std::collections::BTreeMap;

use switchboard_core::platforms_gamemode::{
    classify_display_session, plan_llama_swap_resident_group, DisplaySessionKind,
    LlamaSwapCandidate, DEFAULT_MIN_HEADROOM_MIB,
};
use switchboard_core::CoreError;

fn env_map(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
        .collect()
}

fn candidate(model_id: &str, footprint_mib: u64, context_kv_mib: u64) -> LlamaSwapCandidate {
    LlamaSwapCandidate {
        model_id: model_id.to_string(),
        footprint_mib,
        context_kv_mib,
    }
}

#[test]
fn gamescope_env_classifies_as_steam_game_mode_without_tray() {
    let env = env_map(&[
        ("SteamDeck", "1"),
        ("GAMESCOPE_WAYLAND_DISPLAY", "gamescope-0"),
        ("WAYLAND_DISPLAY", "wayland-0"),
        ("DISPLAY", ":0"),
    ]);
    let policy = classify_display_session(&env);
    assert_eq!(policy.session, DisplaySessionKind::SteamGameMode);
    assert!(policy.is_steam_deck);
    assert!(policy.fullscreen_recommended);
    assert!(!policy.system_tray_available);
    assert_eq!(policy.compositor, "gamescope");
}

#[test]
fn steam_deck_desktop_wayland_keeps_tray_and_windowed_default() {
    let env = env_map(&[
        ("STEAM_DECK", " 1 "),
        ("XDG_CURRENT_DESKTOP", "KDE"),
        ("WAYLAND_DISPLAY", "wayland-0"),
    ]);
    let policy = classify_display_session(&env);
    assert_eq!(policy.session, DisplaySessionKind::DesktopWayland);
    assert!(policy.is_steam_deck);
    assert!(!policy.fullscreen_recommended);
    assert!(policy.system_tray_available);
    assert_eq!(policy.compositor, "wayland");
}

#[test]
fn x11_and_headless_classify_correctly() {
    let x11 = env_map(&[("DISPLAY", ":1"), ("XDG_SESSION_TYPE", "x11")]);
    let x11_policy = classify_display_session(&x11);
    assert_eq!(x11_policy.session, DisplaySessionKind::DesktopX11);
    assert!(!x11_policy.is_steam_deck);
    assert!(!x11_policy.fullscreen_recommended);
    assert!(x11_policy.system_tray_available);
    assert_eq!(x11_policy.compositor, "x11");

    let headless = env_map(&[("WAYLAND_DISPLAY", "   "), ("DISPLAY", "")]);
    let headless_policy = classify_display_session(&headless);
    assert_eq!(headless_policy.session, DisplaySessionKind::Headless);
    assert!(!headless_policy.is_steam_deck);
    assert!(!headless_policy.fullscreen_recommended);
    assert!(!headless_policy.system_tray_available);
    assert_eq!(headless_policy.compositor, "none");
}

#[test]
fn sixty_four_gib_pool_picks_largest_labeller_co_resident() {
    let primary = candidate("qwen3-35b-q4", 22_000, 4_096);
    let labellers = vec![
        candidate("qwen3-0.8b-q8", 900, 256),
        candidate("qwen3-1.5b-q8", 1_800, 512),
        candidate("qwen3-4b-q4", 3_200, 1_024),
    ];
    let plan =
        plan_llama_swap_resident_group(65_536, DEFAULT_MIN_HEADROOM_MIB, &primary, &labellers)
            .expect("plan should succeed");
    assert!(plan.fits_co_resident);
    assert_eq!(plan.chosen_labeller.as_deref(), Some("qwen3-4b-q4"));
    assert_eq!(plan.primary_total_mib, 26_096);
    assert_eq!(plan.labeller_total_mib, 4_224);
    assert_eq!(plan.remaining_headroom_mib, 65_536 - 26_096 - 4_224);
    assert_eq!(plan.swap_group_mode, "persistent-co-resident");
}

#[test]
fn twenty_four_gib_pool_picks_fitting_1_5b_and_skips_oversized_4b() {
    let primary = candidate("qwen3-27b-q4", 17_500, 2_048);
    let labellers = vec![
        candidate("qwen3-4b-q4", 3_200, 1_024),
        candidate("qwen3-1.5b-q8", 1_800, 512),
        candidate("qwen3-0.8b-q8", 900, 256),
    ];
    // 24 GiB = 24_576 MiB; primary_total = 19_548; headroom = 2_048 => 2_980 MiB left for labeller.
    let plan =
        plan_llama_swap_resident_group(24_576, DEFAULT_MIN_HEADROOM_MIB, &primary, &labellers)
            .expect("plan should succeed");
    assert!(plan.fits_co_resident);
    assert_eq!(plan.chosen_labeller.as_deref(), Some("qwen3-1.5b-q8"));
    assert_eq!(plan.labeller_total_mib, 2_312);
    assert_eq!(plan.remaining_headroom_mib, 24_576 - 19_548 - 2_312);
    assert_eq!(plan.swap_group_mode, "persistent-co-resident");
}

#[test]
fn tight_sixteen_gib_pool_falls_back_to_rules_only() {
    let primary = candidate("qwen3-27b-q4", 15_000, 1_024);
    let labellers = vec![candidate("qwen3-0.8b-q8", 900, 256)];
    let plan =
        plan_llama_swap_resident_group(16_384, DEFAULT_MIN_HEADROOM_MIB, &primary, &labellers)
            .expect("plan should return fallback, not error");
    assert!(!plan.fits_co_resident);
    assert_eq!(plan.chosen_labeller, None);
    assert_eq!(plan.primary_total_mib, 16_024);
    assert_eq!(plan.labeller_total_mib, 0);
    assert_eq!(plan.remaining_headroom_mib, 360);
    assert_eq!(plan.swap_group_mode, "primary-only-rules-fallback");
}

#[test]
fn tie_breaking_prefers_smaller_kv_then_lexicographic_id() {
    let primary = candidate("qwen3-27b-q4", 16_000, 2_048);
    let labellers = vec![
        candidate("labeller-b", 2_000, 512),
        candidate("labeller-z", 2_000, 256),
        candidate("labeller-a", 2_000, 256),
    ];
    let plan =
        plan_llama_swap_resident_group(32_768, DEFAULT_MIN_HEADROOM_MIB, &primary, &labellers)
            .expect("plan should succeed");
    assert_eq!(plan.chosen_labeller.as_deref(), Some("labeller-a"));
}

#[test]
fn refuses_zero_pool_empty_model_zero_footprint_and_overflow() {
    let valid_primary = candidate("qwen3-27b-q4", 16_000, 2_048);
    let valid_labeller = candidate("qwen3-0.8b-q8", 900, 256);

    assert!(matches!(
        plan_llama_swap_resident_group(0, DEFAULT_MIN_HEADROOM_MIB, &valid_primary, &[]),
        Err(CoreError::Refused(_))
    ));

    let empty_id = candidate("   ", 900, 256);
    assert!(matches!(
        plan_llama_swap_resident_group(
            32_768,
            DEFAULT_MIN_HEADROOM_MIB,
            &valid_primary,
            &[empty_id]
        ),
        Err(CoreError::Refused(_))
    ));

    let zero_fp = candidate("qwen3-27b-q4", 0, 2_048);
    assert!(matches!(
        plan_llama_swap_resident_group(
            32_768,
            DEFAULT_MIN_HEADROOM_MIB,
            &zero_fp,
            std::slice::from_ref(&valid_labeller)
        ),
        Err(CoreError::Refused(_))
    ));

    let overflow_primary = candidate("qwen3-huge", u64::MAX, 1);
    assert!(matches!(
        plan_llama_swap_resident_group(u64::MAX, DEFAULT_MIN_HEADROOM_MIB, &overflow_primary, &[]),
        Err(CoreError::Refused(_))
    ));
}

#[test]
fn carbon_refuses_duplicate_or_primary_model_id_in_labellers() {
    let primary = candidate("qwen3-27b-q4", 16_000, 2_048);

    let dup_labellers = vec![
        candidate("qwen3-1.5b-q8", 1_800, 512),
        candidate(" qwen3-1.5b-q8 ", 1_900, 256),
    ];
    assert!(matches!(
        plan_llama_swap_resident_group(32_768, DEFAULT_MIN_HEADROOM_MIB, &primary, &dup_labellers),
        Err(CoreError::Refused(_))
    ));

    let self_pair = vec![candidate("qwen3-27b-q4", 1_800, 512)];
    assert!(matches!(
        plan_llama_swap_resident_group(32_768, DEFAULT_MIN_HEADROOM_MIB, &primary, &self_pair),
        Err(CoreError::Refused(_))
    ));
}
