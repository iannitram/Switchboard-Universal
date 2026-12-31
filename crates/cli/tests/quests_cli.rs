use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::{json, Value};

static SEQ: AtomicU64 = AtomicU64::new(0);

fn temp_dir(label: &str) -> PathBuf {
    let id = SEQ.fetch_add(1, Ordering::Relaxed);
    let dir =
        std::env::temp_dir().join(format!("sb-quests-cli-{}-{label}-{id}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("mkdir");
    dir
}

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_switchboard"))
}

#[test]
fn summary_over_events_json_and_repo_filter() {
    let dir = temp_dir("events");
    let ev_path = dir.join("events.json");
    fs::write(
        &ev_path,
        serde_json::to_string(&json!([
            {
                "repo": "org/alpha",
                "issue": 1,
                "closed_day_utc": "2026-12-30",
                "used_local_qwen": true,
                "first_pass_review": true
            },
            {
                "repo": "org/beta",
                "issue": 2,
                "closed_day_utc": "2026-12-31",
                "used_local_qwen": false,
                "first_pass_review": true
            }
        ]))
        .unwrap(),
    )
    .unwrap();

    let all = bin()
        .args([
            "--json",
            "quests",
            "summary",
            "--events",
            ev_path.to_str().unwrap(),
            "--today",
            "2026-12-31",
        ])
        .output()
        .unwrap();
    assert_eq!(all.status.code(), Some(0));
    let v_all: Value = serde_json::from_slice(&all.stdout).unwrap();
    assert_eq!(v_all["total_stars_lit"], 2);
    assert_eq!(v_all["current_streak_days"], 2);

    let filtered = bin()
        .args([
            "quests",
            "summary",
            "--events",
            ev_path.to_str().unwrap(),
            "--today",
            "2026-12-31",
            "--repo",
            "org/alpha",
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(filtered.status.code(), Some(0));
    let v_f: Value = serde_json::from_slice(&filtered.stdout).unwrap();
    assert_eq!(v_f["total_stars_lit"], 1);
    assert_eq!(v_f["local_qwen_stars"], 1);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn badges_over_snapshot_and_jsonl_ledger() {
    let dir = temp_dir("snap");
    let snap_path = dir.join("snap.json");
    let ledger_path = dir.join("ledger.jsonl");

    fs::write(
        &snap_path,
        serde_json::to_string(&json!({
            "repo": "org/alpha",
            "read_at": 1798761000,
            "archived": false,
            "issues": [
                { "number": 1, "title": "S1", "state": "closed", "labels": [], "body": "", "closed_by_pr": 11 },
                { "number": 2, "title": "S2", "state": "closed", "labels": [], "body": "", "closed_by_pr": 12 },
                { "number": 3, "title": "S3", "state": "closed", "labels": [], "body": "", "closed_by_pr": 13 }
            ],
            "pulls": [
                { "number": 11, "title": "P1", "state": "merged", "head_sha": "s1", "head_ref": "b1", "labels": [], "closes": [1], "verdicts": [{"verdict": "PASS", "sha": "s1", "needs_me": false}], "ci_on_head": "success", "draft": false },
                { "number": 12, "title": "P2", "state": "merged", "head_sha": "s2", "head_ref": "b2", "labels": [], "closes": [2], "verdicts": [{"verdict": "PASS", "sha": "s2", "needs_me": false}], "ci_on_head": "success", "draft": false },
                { "number": 13, "title": "P3", "state": "merged", "head_sha": "s3", "head_ref": "b3", "labels": [], "closes": [3], "verdicts": [{"verdict": "PASS", "sha": "s3", "needs_me": false}], "ci_on_head": "success", "draft": false }
            ],
            "milestones": [],
            "labels": []
        }))
        .unwrap(),
    )
    .unwrap();

    fs::write(
        &ledger_path,
        format!(
            "{}\n{}\n",
            json!({"id": "org/alpha#1:build", "lane": "qwen", "outcome": "pass", "source": "ledger", "implicit": false}),
            json!({"id": "org/alpha#2:build", "lane": "qwen", "outcome": "pass", "source": "ledger", "implicit": false})
        ),
    )
    .unwrap();

    let out = bin()
        .args([
            "--role",
            "project-manager",
            "quests",
            "badges",
            "--snapshot",
            snap_path.to_str().unwrap(),
            "--ledger",
            ledger_path.to_str().unwrap(),
            "--today",
            "2026-12-31",
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["badge_count"], 2); // first-light + clean-orbit
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn invalid_today_or_missing_file_returns_exit_1() {
    let dir = temp_dir("errs");
    let ev_path = dir.join("events.json");
    fs::write(&ev_path, "[]").unwrap();

    let bad_date = bin()
        .args([
            "--json",
            "quests",
            "summary",
            "--events",
            ev_path.to_str().unwrap(),
            "--today",
            "2026-02-30",
        ])
        .output()
        .unwrap();
    assert_eq!(bad_date.status.code(), Some(1));

    let missing = bin()
        .args([
            "--json",
            "quests",
            "summary",
            "--events",
            dir.join("missing.json").to_str().unwrap(),
            "--today",
            "2026-12-31",
        ])
        .output()
        .unwrap();
    assert_eq!(missing.status.code(), Some(1));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn conflicting_or_missing_flags_and_bad_role_return_exit_2() {
    for bad_args in [
        vec!["quests"],
        vec!["quests", "unknown"],
        vec!["quests", "summary", "--today", "2026-12-31"],
        vec![
            "quests",
            "summary",
            "--events",
            "a.json",
            "--snapshot",
            "b.json",
            "--today",
            "2026-12-31",
        ],
        vec![
            "quests",
            "summary",
            "--events",
            "a.json",
            "--ledger",
            "l.jsonl",
            "--today",
            "2026-12-31",
        ],
        vec!["--role", "quests", "summary"],
        vec![
            "--role",
            "nope",
            "quests",
            "summary",
            "--events",
            "a.json",
            "--today",
            "2026-12-31",
        ],
    ] {
        let out = bin().args(&bad_args).output().unwrap();
        assert_eq!(
            out.status.code(),
            Some(2),
            "expected exit 2 for {bad_args:?}"
        );
    }
}

#[test]
fn carbon_rejects_duplicate_flags_and_does_not_hijack_pool_flag() {
    let dup = bin()
        .args([
            "quests",
            "summary",
            "--events",
            "a.json",
            "--today",
            "2026-12-30",
            "--today",
            "2026-12-31",
        ])
        .output()
        .unwrap();
    assert_eq!(dup.status.code(), Some(2));

    let non_quests = bin().args(["--pool", "quests", "sky"]).output().unwrap();
    let stderr = String::from_utf8_lossy(&non_quests.stderr);
    assert!(
        !stderr.contains("switchboard quests:"),
        "cli_quests must not hijack `--pool quests`: {stderr}"
    );
}
