use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use switchboard_core::github::Issue;
use switchboard_core::workloop::backlog::{next_per_repo, plan_backlog, ReadinessGap};
use switchboard_core::workloop::progress::{
    hash_worktree, ProgressVerdict, StallGuard, MAX_UNCHANGED_TURNS,
};
use switchboard_core::workloop::{LockedCheck, StarSpec};

static TEST_COUNTER: AtomicU64 = AtomicU64::new(1);

fn temp_dir(label: &str) -> PathBuf {
    let n = TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir =
        std::env::temp_dir().join(format!("sb-workloop-bp-{label}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn star(repo: &str, issue: u64, ready: bool) -> StarSpec {
    StarSpec {
        repo: repo.to_string(),
        issue,
        node_id: None,
        title: format!("Star {issue}"),
        size: "S".to_string(),
        brief: if ready {
            "Implement feature cleanly.".to_string()
        } else {
            String::new()
        },
        files_allowed: if ready {
            vec!["crates/core/src/**".to_string()]
        } else {
            Vec::new()
        },
        locked_test_files: vec!["tests/locked.rs".to_string()],
        code_map_modules: vec!["crates/core/src/workloop".to_string()],
        checks: if ready {
            vec![LockedCheck {
                name: "cargo test".to_string(),
                command: "cargo test".to_string(),
                required_for_good: true,
            }]
        } else {
            Vec::new()
        },
    }
}

fn issue(number: u64, state: &str, body: &str) -> Issue {
    Issue {
        number,
        title: format!("Issue {number}"),
        state: state.to_string(),
        labels: Vec::new(),
        milestone: None,
        body: body.to_string(),
        closed_by_pr: None,
    }
}

#[test]
fn backlog_orders_by_downstream_unblock_and_respects_blocked_and_readiness() {
    let issues = vec![
        issue(1, "open", ""),
        issue(2, "open", "Blocked by #1"),
        issue(3, "open", "Blocked by #2"),
        issue(4, "open", ""),
        issue(5, "open", ""),
    ];
    let stars = vec![
        star("org/app", 5, false),
        star("org/app", 4, true),
        star("org/app", 1, true),
        star("org/app", 2, true),
        star("org/app", 3, true),
    ];
    let plan = plan_backlog(&stars, &issues, &[], &BTreeSet::new());

    assert_eq!(
        plan.ready.iter().map(|s| s.issue).collect::<Vec<_>>(),
        vec![1, 4]
    );
    assert_eq!(plan.blocked.len(), 2);
    assert_eq!(plan.blocked[0], ("org/app#2".to_string(), vec![1]));
    assert_eq!(plan.blocked[1], ("org/app#3".to_string(), vec![2]));
    assert_eq!(plan.not_ready.len(), 1);
    assert_eq!(plan.not_ready[0].0, "org/app#5");
    assert_eq!(
        plan.not_ready[0].1,
        vec![
            ReadinessGap::MissingBrief,
            ReadinessGap::NoLockedChecks,
            ReadinessGap::NoFilesAllowed
        ]
    );
}

#[test]
fn backlog_enforces_one_active_star_per_repo() {
    let issues = vec![
        issue(10, "open", ""),
        issue(11, "open", ""),
        issue(12, "open", ""),
    ];
    let stars = vec![
        star("org/alpha", 10, true),
        star("org/alpha", 11, true),
        star("org/beta", 12, true),
    ];
    let mut active = BTreeSet::new();
    active.insert("org/alpha".to_string());

    let plan = plan_backlog(&stars, &issues, &[], &active);
    assert_eq!(
        plan.ready.iter().map(|s| s.star_id()).collect::<Vec<_>>(),
        vec!["org/beta#12"]
    );
    assert_eq!(plan.busy_repos.len(), 2);

    let open_plan = plan_backlog(&stars, &issues, &[], &BTreeSet::new());
    let picked = next_per_repo(&open_plan);
    assert_eq!(picked.len(), 2);
    assert_eq!(picked[0].star_id(), "org/alpha#10");
    assert_eq!(picked[1].star_id(), "org/beta#12");
}

#[test]
fn hash_worktree_is_deterministic_and_skips_build_dirs() {
    let dir = temp_dir("hash");
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    std::fs::create_dir_all(dir.join("target")).unwrap();
    std::fs::create_dir_all(dir.join("node_modules")).unwrap();
    std::fs::write(dir.join("src/main.rs"), "fn main() {}\n").unwrap();

    let h1 = hash_worktree(&dir).unwrap();
    std::fs::write(dir.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
    std::fs::write(dir.join("target/out"), "binary").unwrap();
    std::fs::write(dir.join("node_modules/pkg.js"), "module.exports = {}").unwrap();
    let h2 = hash_worktree(&dir).unwrap();
    assert_eq!(h1, h2);

    std::fs::write(dir.join("src/main.rs"), "fn main() { println!(\"hi\"); }\n").unwrap();
    let h3 = hash_worktree(&dir).unwrap();
    assert_ne!(h1, h3);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn stall_guard_stops_on_second_unchanged_turn_and_survives_restart() {
    let dir = temp_dir("stall");
    let state_path = dir.join("stall.json");

    let g1 = StallGuard::new(state_path.clone(), MAX_UNCHANGED_TURNS);
    assert_eq!(
        g1.record_turn_pair("aaa", "aaa").unwrap(),
        ProgressVerdict::Unchanged { streak: 1 }
    );

    let g2 = StallGuard::new(state_path.clone(), MAX_UNCHANGED_TURNS);
    assert_eq!(
        g2.record_turn_pair("aaa", "aaa").unwrap(),
        ProgressVerdict::Stalled { streak: 2 }
    );

    assert_eq!(
        g2.record_turn_pair("aaa", "bbb").unwrap(),
        ProgressVerdict::Moved
    );
    assert_eq!(g2.load().unwrap().unchanged_turns, 0);

    let base_guard = StallGuard::new(dir.join("base.json"), MAX_UNCHANGED_TURNS);
    assert_eq!(
        base_guard.record_hash("h1").unwrap(),
        ProgressVerdict::BaselineRecorded
    );
    assert_eq!(
        base_guard.record_hash("h1").unwrap(),
        ProgressVerdict::Unchanged { streak: 1 }
    );
    assert_eq!(
        base_guard.record_hash("h1").unwrap(),
        ProgressVerdict::Stalled { streak: 2 }
    );

    let _ = std::fs::remove_dir_all(&dir);
}
