use switchboard_core::workloop::queue::{
    order_by_prefix, plan_overnight_shift, shared_prefix_bytes, star_prefix_key,
    OvernightShiftWindow,
};
use switchboard_core::workloop::readiness::ReadinessLevel;
use switchboard_core::workloop::{LockedCheck, StarSpec};

fn make_star(
    repo: &str,
    issue: u64,
    modules: &[&str],
    files_allowed: &[&str],
    brief: &str,
) -> StarSpec {
    StarSpec {
        repo: repo.to_string(),
        issue,
        node_id: Some(format!("node-{issue}")),
        title: format!("Issue {issue}"),
        size: "S".to_string(),
        brief: brief.to_string(),
        files_allowed: files_allowed.iter().map(|s| (*s).to_string()).collect(),
        locked_test_files: vec!["tests/smoke.rs".to_string()],
        code_map_modules: modules.iter().map(|s| (*s).to_string()).collect(),
        checks: vec![LockedCheck {
            name: "unit".to_string(),
            command: "cargo test".to_string(),
            required_for_good: true,
        }],
    }
}

#[test]
fn overnight_window_handles_cross_midnight_same_day_and_24h() {
    let default_window = OvernightShiftWindow::default();
    assert_eq!(default_window.start_hour_local, 22);
    assert_eq!(default_window.end_hour_local, 7);
    assert!(default_window.is_active(22));
    assert!(default_window.is_active(23));
    assert!(default_window.is_active(0));
    assert!(default_window.is_active(6));
    assert!(!default_window.is_active(7));
    assert!(!default_window.is_active(14));
    assert!(!default_window.is_active(21));
    assert!(!default_window.is_active(24));

    let same_day = OvernightShiftWindow::new(9, 17).expect("valid window");
    assert!(!same_day.is_active(8));
    assert!(same_day.is_active(9));
    assert!(same_day.is_active(16));
    assert!(!same_day.is_active(17));

    let all_day = OvernightShiftWindow::new(8, 8).expect("valid 24h window");
    assert!(all_day.is_active(0));
    assert!(all_day.is_active(8));
    assert!(all_day.is_active(23));
    assert!(!all_day.is_active(24));

    assert!(OvernightShiftWindow::new(24, 7).is_err());
    assert!(OvernightShiftWindow::new(22, 24).is_err());
}

#[test]
fn prefix_key_is_normalized_and_order_by_prefix_clusters_matches() {
    let s1 = make_star(
        "Org/Alpha",
        1,
        &["mod_b", "mod_a"],
        &["crates/core/src/workloop/queue.rs"],
        "Implement queue ordering.",
    );
    let s2 = make_star(
        "org/beta",
        2,
        &["mod_x"],
        &["crates/cli/src/main.rs"],
        "Update cli flags.",
    );
    let s3 = make_star(
        "org/alpha",
        3,
        &["mod_a", "mod_b"],
        &["crates/core/src/workloop/readiness.rs"],
        "Tighten readiness check.",
    );

    assert_eq!(
        star_prefix_key(&s1),
        "org/alpha|mod_a,mod_b|crates/core/src/workloop"
    );
    assert_eq!(star_prefix_key(&s1), star_prefix_key(&s3));
    assert!(shared_prefix_bytes(&star_prefix_key(&s1), &star_prefix_key(&s3)) > 10);

    let ordered = order_by_prefix(&[s1, s2, s3]);
    let ids: Vec<u64> = ordered.iter().map(|s| s.issue).collect();
    assert_eq!(ids, vec![1, 3, 2]);
}

#[test]
fn plan_overnight_shift_filters_non_local_dedups_repos_and_gates_hours() {
    let alpha_first = make_star(
        "org/alpha",
        10,
        &["workloop"],
        &["crates/core/src/workloop/queue.rs"],
        "Small ready local task A1.",
    );
    let alpha_second = make_star(
        "org/alpha",
        11,
        &["workloop"],
        &["crates/core/src/workloop/queue.rs"],
        "Second task in same repo should be deduped.",
    );
    let beta_ready = make_star(
        "org/beta",
        20,
        &["cli"],
        &["crates/cli/src/cli_workloop.rs"],
        "Small ready local task B1.",
    );
    let missing_spec = StarSpec {
        brief: String::new(),
        checks: Vec::new(),
        ..make_star("org/gamma", 30, &["docs"], &["docs/code-map.md"], "")
    };
    let stars = vec![alpha_first, alpha_second, beta_ready, missing_spec];
    let window = OvernightShiftWindow::default();

    let inactive = plan_overnight_shift(&stars, window, 12, 32_768, 50);
    assert!(!inactive.active);
    assert!(inactive.queued.is_empty());
    assert_eq!(inactive.deferred_non_local.len(), 1);
    assert_eq!(
        inactive.deferred_non_local[0].1,
        ReadinessLevel::MissingSpec
    );

    let active = plan_overnight_shift(&stars, window, 23, 32_768, 50);
    assert!(active.active);
    assert_eq!(active.deferred_non_local.len(), 1);
    let queued_issues: Vec<u64> = active.queued.iter().map(|s| s.issue).collect();
    assert_eq!(queued_issues, vec![10, 20]);
}
