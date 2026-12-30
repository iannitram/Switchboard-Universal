//! Wave 24 integration tests: `switchboard unit {frontier,next,claim,release} [--json]`.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::{json, Value};
use switchboard_core::github::snapshot::{Issue, RepoSnapshot, SnapshotStore};

static SEQ: AtomicU64 = AtomicU64::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new(label: &str) -> Self {
        let n = SEQ.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("sb-unit-fc-{label}-{}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp dir");
        Self(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_switchboard"))
}

fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .expect("git");
    assert!(
        out.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn init_state_remote(root: &Path) -> PathBuf {
    let remote = root.join("state-remote.git");
    fs::create_dir_all(&remote).unwrap();
    git(&remote, &["init", "--bare"]);

    let seed = root.join("state-seed");
    fs::create_dir_all(&seed).unwrap();
    git(&seed, &["init"]);
    git(&seed, &["config", "user.name", "test"]);
    git(
        &seed,
        &["config", "user.email", "test@users.noreply.github.com"],
    );
    git(&seed, &["checkout", "-b", "fleet-state"]);
    fs::write(seed.join("README.md"), "fleet-state\n").unwrap();
    git(&seed, &["add", "README.md"]);
    git(&seed, &["commit", "-m", "init fleet-state"]);
    git(
        &seed,
        &["remote", "add", "origin", remote.to_str().unwrap()],
    );
    git(&seed, &["push", "origin", "fleet-state"]);
    remote
}

fn roadmap_md() -> &'static str {
    "# Roadmap: Demo\n\n\
Updated: 2026-12-30\n\n\
features:\n\
- core: Core (release: 1.0)\n\n\
nodes:\n\
- n1: First (feature: core, type: build, size: easy, after: none)\n\
- n2: Second (feature: core, type: build, size: medium, after: n1)\n\n\
unspecified:\n"
}

#[test]
fn frontier_next_claim_and_release_lifecycle() {
    let tmp = TempDir::new("lifecycle");
    let clone = tmp.path().join("demo");
    let data = tmp.path().join("data");
    fs::create_dir_all(&clone).unwrap();
    fs::create_dir_all(&data).unwrap();
    fs::write(clone.join("ROADMAP.md"), roadmap_md()).unwrap();
    let remote = init_state_remote(tmp.path());

    let snap = RepoSnapshot {
        repo: "example/demo".to_string(),
        issues: vec![
            Issue {
                number: 1,
                title: "First".to_string(),
                state: "open".to_string(),
                labels: vec!["node:n1".to_string()],
                milestone: Some("1.0".to_string()),
                body: String::new(),
                closed_by_pr: None,
            },
            Issue {
                number: 2,
                title: "Second".to_string(),
                state: "open".to_string(),
                labels: vec!["node:n2".to_string()],
                milestone: Some("1.0".to_string()),
                body: "Blocked by #1".to_string(),
                closed_by_pr: None,
            },
        ],
        ..Default::default()
    };
    SnapshotStore::new(&data).save(&snap).unwrap();

    // Frontier has #1 ready (unblocking #2), open_units == 2.
    let f_out = bin()
        .env("SWITCHBOARD_DATA", &data)
        .env("SWITCHBOARD_STATE_REMOTE", &remote)
        .args([
            "unit",
            "frontier",
            "example/demo",
            "--clone",
            clone.to_str().unwrap(),
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(f_out.status.code(), Some(0));
    let fv: Value = serde_json::from_slice(&f_out.stdout).unwrap();
    assert_eq!(fv["frontier"], json!([1]));
    assert_eq!(fv["open_units"], 2);
    assert_eq!(fv["fog_items"], 0);

    // Next chooses #1.
    let n_out = bin()
        .env("SWITCHBOARD_DATA", &data)
        .env("SWITCHBOARD_STATE_REMOTE", &remote)
        .args([
            "unit",
            "next",
            "example/demo",
            "--machine",
            "worker-a",
            "--clone",
            clone.to_str().unwrap(),
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(n_out.status.code(), Some(0));
    let nv: Value = serde_json::from_slice(&n_out.stdout).unwrap();
    assert_eq!(nv["unit"], 1);

    // Claim #1 succeeds; second claim exits 75; claiming blocked #2 exits 75.
    let c1 = bin()
        .env("SWITCHBOARD_DATA", &data)
        .env("SWITCHBOARD_STATE_REMOTE", &remote)
        .args([
            "unit",
            "claim",
            "example/demo#1",
            "--machine",
            "worker-a",
            "--base-sha",
            "abc1234",
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(
        c1.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&c1.stderr)
    );
    let cv: Value = serde_json::from_slice(&c1.stdout).unwrap();
    assert_eq!(cv["claimed_by"], "worker-a");

    let c_dup = bin()
        .env("SWITCHBOARD_DATA", &data)
        .env("SWITCHBOARD_STATE_REMOTE", &remote)
        .args([
            "unit",
            "claim",
            "example/demo#1",
            "--machine",
            "worker-b",
            "--base-sha",
            "abc1234",
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(c_dup.status.code(), Some(75));

    let c_blocked = bin()
        .env("SWITCHBOARD_DATA", &data)
        .env("SWITCHBOARD_STATE_REMOTE", &remote)
        .args([
            "unit",
            "claim",
            "example/demo#2",
            "--machine",
            "worker-b",
            "--base-sha",
            "abc1234",
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(c_blocked.status.code(), Some(75));

    // With #1 claimed and #2 blocked, frontier is empty while open_units == 2 -> exits 75.
    let f_empty = bin()
        .env("SWITCHBOARD_DATA", &data)
        .env("SWITCHBOARD_STATE_REMOTE", &remote)
        .args([
            "unit",
            "frontier",
            "example/demo",
            "--clone",
            clone.to_str().unwrap(),
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(f_empty.status.code(), Some(75));

    // Release with --reason split exits 1 and KEEPS the claim!
    let r_split = bin()
        .env("SWITCHBOARD_DATA", &data)
        .env("SWITCHBOARD_STATE_REMOTE", &remote)
        .args([
            "unit",
            "release",
            "example/demo#1",
            "--reason",
            "split",
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(r_split.status.code(), Some(1));
    let rsv: Value = serde_json::from_slice(&r_split.stdout).unwrap();
    assert_eq!(rsv["needs"], "split");
    assert_eq!(rsv["released"], false);

    // Invalid --reason exits 2 and keeps the claim!
    let r_bad = bin()
        .env("SWITCHBOARD_DATA", &data)
        .env("SWITCHBOARD_STATE_REMOTE", &remote)
        .args([
            "unit",
            "release",
            "example/demo#1",
            "--reason",
            "bogus",
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(r_bad.status.code(), Some(2));

    // Release with --reason wait removes the claim and exits 0.
    let r_wait = bin()
        .env("SWITCHBOARD_DATA", &data)
        .env("SWITCHBOARD_STATE_REMOTE", &remote)
        .args([
            "unit",
            "release",
            "example/demo#1",
            "--reason",
            "wait",
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(r_wait.status.code(), Some(0));
    let rwv: Value = serde_json::from_slice(&r_wait.stdout).unwrap();
    assert_eq!(rwv["released"], true);
}

#[test]
fn stale_hours_validation_and_complete_roadmap_exit_zero() {
    let tmp = TempDir::new("complete");
    let clone = tmp.path().join("demo");
    let data = tmp.path().join("data");
    fs::create_dir_all(&clone).unwrap();
    fs::create_dir_all(&data).unwrap();
    fs::write(clone.join("ROADMAP.md"), roadmap_md()).unwrap();
    let remote = init_state_remote(tmp.path());

    for bad_hrs in ["NaN", "-1", "inf", "abc"] {
        let bad = bin()
            .env("SWITCHBOARD_DATA", &data)
            .env("SWITCHBOARD_STATE_REMOTE", &remote)
            .args([
                "unit",
                "release",
                "example/demo",
                "--stale-hours",
                bad_hrs,
                "--json",
            ])
            .output()
            .unwrap();
        assert_eq!(bad.status.code(), Some(2), "bad_hrs={bad_hrs}");
    }

    // No stale claims -> exit 75.
    let reap_none = bin()
        .env("SWITCHBOARD_DATA", &data)
        .env("SWITCHBOARD_STATE_REMOTE", &remote)
        .args([
            "unit",
            "release",
            "example/demo",
            "--stale-hours",
            "6",
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(reap_none.status.code(), Some(75));

    // When all unit issues are closed (`open_units == 0`), `unit frontier` exits 0 for check-roadmap-complete!
    let snap = RepoSnapshot {
        repo: "example/demo".to_string(),
        issues: vec![Issue {
            number: 1,
            title: "First".to_string(),
            state: "closed".to_string(),
            labels: vec!["node:n1".to_string()],
            milestone: Some("1.0".to_string()),
            body: String::new(),
            closed_by_pr: Some(5),
        }],
        ..Default::default()
    };
    SnapshotStore::new(&data).save(&snap).unwrap();

    let f_done = bin()
        .env("SWITCHBOARD_DATA", &data)
        .env("SWITCHBOARD_STATE_REMOTE", &remote)
        .args([
            "unit",
            "frontier",
            "example/demo",
            "--clone",
            clone.to_str().unwrap(),
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(f_done.status.code(), Some(0));
    let fv: Value = serde_json::from_slice(&f_done.stdout).unwrap();
    assert_eq!(fv["open_units"], 0);
    assert_eq!(fv["fog_items"], 0);
}
