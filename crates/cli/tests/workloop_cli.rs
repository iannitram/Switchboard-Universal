use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::{json, Value};

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn temp_dir(prefix: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("{prefix}-{}-{n}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_switchboard"))
}

fn sample_star(repo: &str, issue: u64, module: &str, file: &str, brief: &str) -> Value {
    json!({
        "repo": repo,
        "issue": issue,
        "node_id": format!("node-{issue}"),
        "title": format!("Task {issue}"),
        "size": "S",
        "brief": brief,
        "files_allowed": [file],
        "locked_test_files": ["tests/smoke.rs"],
        "code_map_modules": [module],
        "checks": [
            {
                "name": "unit",
                "command": "cargo test",
                "required_for_good": true
            }
        ]
    })
}

#[test]
fn workloop_readiness_json_reports_ready_local() {
    let dir = temp_dir("sw-wl-readiness");
    let stars_path = dir.join("stars.json");
    let stars = json!([sample_star(
        "org/alpha",
        1,
        "crates/core/src/workloop",
        "crates/core/src/workloop/queue.rs",
        "Implement prefix queue."
    )]);
    fs::write(&stars_path, serde_json::to_string_pretty(&stars).unwrap()).unwrap();

    let output = bin()
        .args([
            "workloop",
            "readiness",
            "--stars",
            stars_path.to_str().unwrap(),
            "--window-tokens",
            "32768",
            "--share-pct",
            "50",
            "--json",
        ])
        .output()
        .expect("run switchboard workloop readiness");

    assert_eq!(output.status.code(), Some(0));
    let v: Value = serde_json::from_slice(&output.stdout).expect("parse json stdout");
    assert_eq!(v["ready_local"], 1);
    assert_eq!(v["reports"].as_array().map(|a| a.len()), Some(1));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn workloop_backlog_json_orders_by_prefix_and_evaluates_shift() {
    let dir = temp_dir("sw-wl-backlog");
    let stars_path = dir.join("stars.json");
    let issues_path = dir.join("issues.json");

    let stars = json!([
        sample_star(
            "org/alpha",
            1,
            "workloop",
            "crates/core/src/workloop/queue.rs",
            "First alpha task."
        ),
        sample_star(
            "org/beta",
            2,
            "cli",
            "crates/cli/src/cli_workloop.rs",
            "Beta task."
        ),
        sample_star(
            "org/alpha",
            3,
            "workloop",
            "crates/core/src/workloop/readiness.rs",
            "Second alpha task."
        ),
    ]);
    let issues = json!([
        { "number": 1, "title": "Task 1", "state": "open", "body": "", "labels": [], "milestone": null, "closed_by_pr": null },
        { "number": 2, "title": "Task 2", "state": "open", "body": "", "labels": [], "milestone": null, "closed_by_pr": null },
        { "number": 3, "title": "Task 3", "state": "open", "body": "", "labels": [], "milestone": null, "closed_by_pr": null }
    ]);
    fs::write(&stars_path, serde_json::to_string_pretty(&stars).unwrap()).unwrap();
    fs::write(&issues_path, serde_json::to_string_pretty(&issues).unwrap()).unwrap();

    let output = bin()
        .args([
            "workloop",
            "backlog",
            "--stars",
            stars_path.to_str().unwrap(),
            "--issues",
            issues_path.to_str().unwrap(),
            "--shift-hour",
            "23",
            "--window-tokens",
            "32768",
            "--json",
        ])
        .output()
        .expect("run switchboard workloop backlog");

    assert_eq!(output.status.code(), Some(0));
    let v: Value = serde_json::from_slice(&output.stdout).expect("parse json stdout");
    assert_eq!(v["shift"]["active"], true);
    let ready = v["ready"].as_array().expect("ready array");
    assert_eq!(ready.len(), 3);
    assert_eq!(ready[0]["issue"], 1);
    assert_eq!(ready[1]["issue"], 3);
    assert_eq!(ready[2]["issue"], 2);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn workloop_packet_json_builds_prompt_with_code_map() {
    let dir = temp_dir("sw-wl-packet");
    let star_path = dir.join("star.json");
    let map_path = dir.join("code-map.md");

    let star = sample_star(
        "org/alpha",
        4,
        "crates/core/src/workloop/queue.rs",
        "crates/core/src/workloop/queue.rs",
        "Build packet test brief.",
    );
    fs::write(&star_path, serde_json::to_string_pretty(&star).unwrap()).unwrap();
    fs::write(
        &map_path,
        "`crates/core/src/workloop/queue.rs` · present · Prefix ordering helpers.\n",
    )
    .unwrap();

    let output = bin()
        .args([
            "workloop",
            "packet",
            "--star",
            star_path.to_str().unwrap(),
            "--code-map",
            map_path.to_str().unwrap(),
            "--window-tokens",
            "32768",
            "--share-pct",
            "50",
            "--json",
        ])
        .output()
        .expect("run switchboard workloop packet");

    assert_eq!(output.status.code(), Some(0));
    let v: Value = serde_json::from_slice(&output.stdout).expect("parse json stdout");
    assert!(v["budget_bytes"].as_u64().unwrap_or(0) > 0);
    assert!(v["used_bytes"].as_u64().unwrap_or(0) > 0);
    assert!(v["prompt"]
        .as_str()
        .unwrap_or("")
        .contains("Build packet test brief."));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn workloop_replay_json_exits_0_on_pass_and_1_on_fail() {
    let dir = temp_dir("sw-wl-replay");
    let scratch = dir.join("scratch");
    let pass_path = dir.join("pass.json");
    let fail_path = dir.join("fail.json");

    let caps = json!({
        "max_rounds": 2,
        "tries_per_model": 2,
        "max_unchanged_turns": 2,
        "packet_share_pct": 50,
        "local_only": true
    });
    let pass_fixtures = json!([
        {
            "name": "pass-case",
            "star": sample_star(
                "org/alpha",
                5,
                "workloop",
                "crates/core/src/workloop/queue.rs",
                "Replay pass case."
            ),
            "caps": caps,
            "window_tokens": 32768,
            "turns": [
                {
                    "changed_files": ["crates/core/src/workloop/queue.rs"],
                    "insertions": 5,
                    "deletions": 1,
                    "worktree_moved": true,
                    "closing_lines": "done",
                    "checks": [
                        {
                            "name": "unit",
                            "status": "good",
                            "exit_code": 0,
                            "reason": "ok",
                            "output": "ok"
                        }
                    ]
                }
            ],
            "expected_outcome": "ready_for_pr"
        }
    ]);
    let fail_fixtures = json!([
        {
            "name": "fail-case",
            "star": sample_star(
                "org/alpha",
                6,
                "workloop",
                "crates/core/src/workloop/queue.rs",
                "Replay mismatch case."
            ),
            "caps": caps,
            "window_tokens": 32768,
            "turns": [
                {
                    "changed_files": ["crates/core/src/workloop/queue.rs"],
                    "insertions": 5,
                    "deletions": 1,
                    "worktree_moved": true,
                    "closing_lines": "done",
                    "checks": [
                        {
                            "name": "unit",
                            "status": "good",
                            "exit_code": 0,
                            "reason": "ok",
                            "output": "ok"
                        }
                    ]
                }
            ],
            "expected_outcome": "needs_split"
        }
    ]);
    fs::write(
        &pass_path,
        serde_json::to_string_pretty(&pass_fixtures).unwrap(),
    )
    .unwrap();
    fs::write(
        &fail_path,
        serde_json::to_string_pretty(&fail_fixtures).unwrap(),
    )
    .unwrap();

    let pass_out = bin()
        .args([
            "workloop",
            "replay",
            "--fixtures",
            pass_path.to_str().unwrap(),
            "--scratch",
            scratch.to_str().unwrap(),
            "--json",
        ])
        .output()
        .expect("run replay pass");
    assert_eq!(pass_out.status.code(), Some(0));
    let v: Value = serde_json::from_slice(&pass_out.stdout).unwrap();
    assert_eq!(v["all_passed"], true);

    let fail_out = bin()
        .args([
            "workloop",
            "replay",
            "--fixtures",
            fail_path.to_str().unwrap(),
            "--scratch",
            scratch.to_str().unwrap(),
            "--json",
        ])
        .output()
        .expect("run replay fail");
    assert_eq!(fail_out.status.code(), Some(1));
    let fv: Value = serde_json::from_slice(&fail_out.stdout).unwrap();
    assert_eq!(fv["all_passed"], false);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn workloop_usage_errors_exit_2_with_error_json() {
    let missing_sub = bin()
        .args(["workloop", "--json"])
        .output()
        .expect("run workloop missing subcommand");
    assert_eq!(missing_sub.status.code(), Some(2));
    let v: Value = serde_json::from_slice(&missing_sub.stdout).expect("parse usage error json");
    assert!(v.get("error").is_some());

    let unknown_sub = bin()
        .args(["workloop", "bogus", "--json"])
        .output()
        .expect("run workloop unknown subcommand");
    assert_eq!(unknown_sub.status.code(), Some(2));
    let v: Value = serde_json::from_slice(&unknown_sub.stdout).expect("parse usage error json");
    assert!(v.get("error").is_some());

    let unknown_before = bin()
        .args(["--bogus", "workloop", "readiness", "--json"])
        .output()
        .expect("run workloop unknown global flag");
    assert_eq!(unknown_before.status.code(), Some(2));

    let unknown_sub_flag = bin()
        .args([
            "workloop",
            "readiness",
            "--stars",
            "s.json",
            "--bogus",
            "--json",
        ])
        .output()
        .expect("run workloop unknown sub flag");
    assert_eq!(unknown_sub_flag.status.code(), Some(2));

    let trailing_val_flag = bin()
        .args(["workloop", "readiness", "--json", "--stars"])
        .output()
        .expect("run workloop trailing --stars");
    assert_eq!(trailing_val_flag.status.code(), Some(2));

    let extra_positional = bin()
        .args([
            "workloop",
            "readiness",
            "--stars",
            "s.json",
            "extra",
            "--json",
        ])
        .output()
        .expect("run workloop extra positional");
    assert_eq!(extra_positional.status.code(), Some(2));

    let missing_flag = bin()
        .args(["workloop", "readiness", "--json"])
        .output()
        .expect("run workloop readiness missing flag");
    assert_eq!(missing_flag.status.code(), Some(2));
    let v: Value = serde_json::from_slice(&missing_flag.stdout).expect("parse usage error json");
    assert!(v.get("error").is_some());
}
