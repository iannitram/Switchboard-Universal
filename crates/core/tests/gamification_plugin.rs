use switchboard_core::gamification::{
    evaluate_quests, gamification_manifest, StarClosureEvent, GAMIFICATION_PLUGIN_ID,
};
use switchboard_core::plugins::{validate_manifest, PluginRegistry, CORE_VIEWS};
use switchboard_core::rules::Role;

fn closure(repo: &str, issue: u64, day: &str, qwen: bool, first_pass: bool) -> StarClosureEvent {
    StarClosureEvent {
        repo: repo.to_string(),
        issue,
        closed_day_utc: day.to_string(),
        used_local_qwen: qwen,
        first_pass_review: first_pass,
    }
}

#[test]
fn manifest_passes_validation_and_avoids_core_collisions() {
    let manifest = gamification_manifest();
    assert_eq!(manifest.id, GAMIFICATION_PLUGIN_ID);
    validate_manifest(&manifest).expect("manifest must be valid");
    assert_eq!(manifest.commands[0].name, "gamification-quests");
    for view in &manifest.views {
        assert!(!CORE_VIEWS.contains(&view.id.as_str()));
    }
}

#[test]
fn registry_scopes_mcp_tool_to_project_manager() {
    let mut registry = PluginRegistry::default();
    registry
        .register(gamification_manifest())
        .expect("register");

    assert!(registry.visible_mcp_tools(None, false).is_empty());
    assert!(registry
        .visible_mcp_tools(Some(&Role::Satellite), false)
        .is_empty());
    assert!(registry
        .visible_mcp_tools(Some(&Role::BudgetManager), false)
        .is_empty());
    // Note: in `plugins.rs`, pure-Read role-scoped tools remain visible in a job worktree (MCP-3 only strips non-Read tools).
    assert_eq!(
        registry
            .visible_mcp_tools(Some(&Role::ProjectManager), true)
            .len(),
        1
    );

    let pm_tools = registry.visible_mcp_tools(Some(&Role::ProjectManager), false);
    assert_eq!(pm_tools.len(), 1);
    assert_eq!(pm_tools[0].name, "gamification_quests");
}

#[test]
fn deduplicates_replayed_star_closures_deterministically() {
    let events = vec![
        closure("org/alpha", 42, "2026-12-30", false, true),
        closure("org/alpha", 42, "2026-12-29", true, false),
        closure("org/alpha", 42, "2026-12-30", false, false),
    ];

    let s = evaluate_quests(&events, "2026-12-30").expect("evaluate");
    assert_eq!(s.total_stars_lit, 1);
    assert_eq!(s.local_qwen_stars, 1);
    assert_eq!(s.first_pass_stars, 1);
    assert_eq!(s.xp, 175);
    assert_eq!(s.level, 1);
    assert_eq!(s.longest_streak_days, 1);
    assert_eq!(s.current_streak_days, 1);
}

#[test]
fn computes_streak_across_year_boundary() {
    let events = vec![
        closure("org/alpha", 1, "2026-12-31", false, false),
        closure("org/alpha", 2, "2027-01-01", false, false),
        closure("org/alpha", 3, "2027-01-02", false, false),
    ];

    let s = evaluate_quests(&events, "2027-01-02").expect("evaluate");
    assert_eq!(s.longest_streak_days, 3);
    assert_eq!(s.current_streak_days, 3);
    assert!(s.badges.iter().any(|b| b.id == "constellation-streak"));
}

#[test]
fn awards_all_badges_and_levels_from_xp() {
    let events = vec![
        closure("org/alpha", 1, "2026-12-27", true, true),
        closure("org/alpha", 2, "2026-12-28", true, true),
        closure("org/alpha", 3, "2026-12-29", true, true),
        closure("org/alpha", 4, "2026-12-30", true, false),
        closure("org/alpha", 5, "2026-12-30", true, false),
    ];

    let s = evaluate_quests(&events, "2026-12-30").expect("evaluate");
    assert_eq!(s.xp, 775);
    assert_eq!(s.level, 2);
    let ids: Vec<&str> = s.badges.iter().map(|b| b.id.as_str()).collect();
    assert_eq!(
        ids,
        vec![
            "first-light",
            "local-artisan",
            "clean-orbit",
            "constellation-streak"
        ]
    );
}

#[test]
fn current_streak_resets_when_gap_exceeds_one_day() {
    let events = vec![
        closure("org/alpha", 1, "2026-12-20", false, false),
        closure("org/alpha", 2, "2026-12-21", false, false),
        closure("org/alpha", 3, "2026-12-22", false, false),
    ];

    assert_eq!(
        evaluate_quests(&events, "2026-12-23")
            .unwrap()
            .current_streak_days,
        3
    );
    let expired = evaluate_quests(&events, "2026-12-24").unwrap();
    assert_eq!(expired.current_streak_days, 0);
    assert_eq!(expired.longest_streak_days, 3);
}

#[test]
fn rejects_invalid_dates_future_dates_empty_repo_and_zero_issue() {
    let valid = vec![closure("org/alpha", 1, "2026-12-30", false, false)];
    assert!(evaluate_quests(&valid, "2026-02-29").is_err());
    assert!(evaluate_quests(&valid, "2026-13-01").is_err());
    assert!(evaluate_quests(&valid, "bad").is_err());
    assert!(evaluate_quests(&[closure("", 1, "2026-12-30", false, false)], "2026-12-30").is_err());
    assert!(evaluate_quests(
        &[closure("-bad/repo", 1, "2026-12-30", false, false)],
        "2026-12-30"
    )
    .is_err());
    assert!(evaluate_quests(
        &[closure("no-slash", 1, "2026-12-30", false, false)],
        "2026-12-30"
    )
    .is_err());
    assert!(evaluate_quests(
        &[closure("org/alpha", 0, "2026-12-30", false, false)],
        "2026-12-30"
    )
    .is_err());
    assert!(evaluate_quests(
        &[closure("org/alpha", 1, "2026-12-32", false, false)],
        "2026-12-30"
    )
    .is_err());
    assert!(evaluate_quests(
        &[closure("org/alpha", 1, "2026-12-31", false, false)],
        "2026-12-30"
    )
    .is_err());
}
