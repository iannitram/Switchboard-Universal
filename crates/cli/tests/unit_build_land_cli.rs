//! Wave 25 integration tests: `switchboard unit {job,red-check,codemap-check,open-pr,resolve}`.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::{json, Value};
use switchboard_core::github::snapshot::{Issue, RepoSnapshot, SnapshotStore};
use switchboard_core::unit::land::RECORD_MARK;

static SEQ: AtomicU64 = AtomicU64::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new(label: &str) -> Self {
        let n = SEQ.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("sb-unit-bl-{label}-{}-{n}", std::process::id()));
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

fn git(dir: &Path, args: &[&str]) -> String {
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
    String::from_utf8_lossy(&out.stdout).trim().to_string()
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

fn write_file(path: &Path, text: &str) {
    if let Some(p) = path.parent() {
        fs::create_dir_all(p).unwrap();
    }
    fs::write(path, text).unwrap();
}

#[test]
fn unit_job_red_check_codemap_open_pr_and_resolve() {
    let tmp = TempDir::new("e2e");
    let origin = tmp.path().join("origin.git");
    fs::create_dir_all(&origin).unwrap();
    git(&origin, &["init", "--bare"]);

    let dev = tmp.path().join("dev");
    let clone = dev.join("demo");
    fs::create_dir_all(&clone).unwrap();
    git(&clone, &["init", "-b", "main"]);
    git(&clone, &["config", "user.name", "test"]);
    git(
        &clone,
        &["config", "user.email", "test@users.noreply.github.com"],
    );
    git(
        &clone,
        &["remote", "add", "origin", origin.to_str().unwrap()],
    );

    write_file(
        &clone.join("ROADMAP.md"),
        "# Roadmap: Demo\n\nUpdated: 2026-12-30\n\nfeatures:\n- core: Core (release: 1.0)\n\nnodes:\n- n1: First (feature: core, type: build, size: easy, after: none)\n\nunspecified:\n",
    );
    write_file(
        &clone.join("roadmap/nodes/n1.json"),
        &serde_json::to_string_pretty(&json!({
            "id": "n1",
            "what": "Implement src/lib.rs",
            "expectations": ["returns 42"],
            "files_allowed": ["src/lib.rs", "docs/code-map.md"],
            "test_files": ["tests/n1.rs"],
            "verify": [{"name": "unit-tests", "cmd": "cargo test"}],
            "code_map_entries": ["src/lib.rs"]
        }))
        .unwrap(),
    );
    write_file(
        &clone.join("docs/code-map.md"),
        "# Code map\n\nUpdated: 2026-12-30\n\nmodules:\n- n1: src/lib.rs (planned)\n\n`src/lib.rs` · planned · Entry module.\n",
    );
    write_file(&clone.join("src/lib.rs"), "pub fn val() -> i32 { 0 }\n");
    git(&clone, &["add", "."]);
    git(&clone, &["commit", "-m", "base"]);
    git(&clone, &["push", "origin", "main"]);
    let base_sha = git(&clone, &["rev-parse", "HEAD"]);

    let data = tmp.path().join("data");
    fs::create_dir_all(&data).unwrap();
    let remote = init_state_remote(tmp.path());

    SnapshotStore::new(&data)
        .save(&RepoSnapshot {
            repo: "example/demo".to_string(),
            issues: vec![Issue {
                number: 7,
                title: "First".to_string(),
                state: "open".to_string(),
                labels: vec!["node:n1".to_string()],
                milestone: Some("1.0".to_string()),
                body: String::new(),
                closed_by_pr: None,
            }],
            ..Default::default()
        })
        .unwrap();

    // Claim unit #7.
    let c_out = bin()
        .env("SWITCHBOARD_DATA", &data)
        .env("SWITCHBOARD_STATE_REMOTE", &remote)
        .args([
            "unit",
            "claim",
            "example/demo#7",
            "--machine",
            "worker-1",
            "--base-sha",
            &base_sha,
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(c_out.status.code(), Some(0));

    // Write unit job.
    let jobs_dir = tmp.path().join("jobs");
    let j_out = bin()
        .env("SWITCHBOARD_DATA", &data)
        .env("SWITCHBOARD_STATE_REMOTE", &remote)
        .env("SWITCHBOARD_DEV_ROOT", &dev)
        .args([
            "unit",
            "job",
            "example/demo#7",
            "--lane",
            "qwen-local",
            "--out",
            jobs_dir.to_str().unwrap(),
            "--clone",
            clone.to_str().unwrap(),
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(
        j_out.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&j_out.stderr)
    );
    let jv: Value = serde_json::from_slice(&j_out.stdout).unwrap();
    assert_eq!(jv["id"], "unit-7-n1");
    assert!(jv["brief_bytes"].as_u64().unwrap() <= 24_000);

    // Red-check: unknown branch must fail (exit 1), never fall back to main!
    let rc_bad_br = bin()
        .args([
            "unit",
            "red-check",
            clone.to_str().unwrap(),
            "--branch",
            "no-such-branch",
            "--cmd",
            "echo 'test result: FAILED. 0 passed; 1 failed' && exit 1",
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(rc_bad_br.status.code(), Some(1));

    // Red-check on valid branch with failing Rust test output exits 0.
    let rc_ok = bin()
        .args([
            "unit",
            "red-check",
            clone.to_str().unwrap(),
            "--branch",
            "main",
            "--cmd",
            "echo 'test result: FAILED. 0 passed; 1 failed; 0 ignored' && exit 101",
            "--expect-text",
            "1 failed",
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(rc_ok.status.code(), Some(0));

    // Create feature branch updating src/lib.rs and moving code-map entry from planned -> present.
    git(&clone, &["checkout", "-b", "feat/n1"]);
    write_file(&clone.join("src/lib.rs"), "pub fn val() -> i32 { 42 }\n");
    write_file(
        &clone.join("docs/code-map.md"),
        "# Code map\n\nUpdated: 2026-12-30\n\nmodules:\n- n1: src/lib.rs (present)\n\n`src/lib.rs` · present · Entry module.\n",
    );
    git(&clone, &["add", "."]);
    git(&clone, &["commit", "-m", "implement n1"]);

    // Three-dot range is rejected with exit 2.
    let cm_bad = bin()
        .args([
            "unit",
            "codemap-check",
            clone.to_str().unwrap(),
            "--range",
            "main...feat/n1",
            "--node",
            "n1",
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(cm_bad.status.code(), Some(2));

    // Two-dot codemap-check passes with stale == [] and unmapped == [].
    let cm_ok = bin()
        .args([
            "unit",
            "codemap-check",
            clone.to_str().unwrap(),
            "--range",
            &format!("{base_sha}..feat/n1"),
            "--node",
            "n1",
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(
        cm_ok.status.code(),
        Some(0),
        "stdout: {}",
        String::from_utf8_lossy(&cm_ok.stdout)
    );
    let cmv: Value = serde_json::from_slice(&cm_ok.stdout).unwrap();
    assert_eq!(cmv["stale"], json!([]));
    assert_eq!(cmv["unmapped"], json!([]));

    // Open PR from done card.
    let card_path = tmp.path().join("done-card.json");
    write_file(
        &card_path,
        &serde_json::to_string_pretty(&json!({
            "branch": "feat/n1",
            "machine": "worker-1",
            "model": "qwen4",
            "checks": [
                {"name": "unit-tests", "status": "passed"}
            ]
        }))
        .unwrap(),
    );
    let pr_out = bin()
        .env("SWITCHBOARD_DATA", &data)
        .args([
            "unit",
            "open-pr",
            "example/demo#7",
            "--card",
            card_path.to_str().unwrap(),
            "--clone",
            clone.to_str().unwrap(),
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(
        pr_out.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&pr_out.stderr)
    );
    let prv: Value = serde_json::from_slice(&pr_out.stdout).unwrap();
    assert_eq!(prv["pr"], 1);

    let snap_after_pr = SnapshotStore::new(&data)
        .load("example/demo")
        .unwrap()
        .unwrap();
    assert_eq!(snap_after_pr.pulls.len(), 1);
    assert!(snap_after_pr.pulls[0]
        .labels
        .contains(&"by:worker-1".to_string()));
    assert!(snap_after_pr.pulls[0]
        .labels
        .contains(&"model:qwen4".to_string()));

    // Resolve: --pr 0 must exit 2; --pr 1 writes resolution marker, closes issue, and releases claim.
    let res_zero = bin()
        .env("SWITCHBOARD_DATA", &data)
        .env("SWITCHBOARD_STATE_REMOTE", &remote)
        .args(["unit", "resolve", "example/demo#7", "--pr", "0", "--json"])
        .output()
        .unwrap();
    assert_eq!(res_zero.status.code(), Some(2));

    let res_ok = bin()
        .env("SWITCHBOARD_DATA", &data)
        .env("SWITCHBOARD_STATE_REMOTE", &remote)
        .args(["unit", "resolve", "example/demo#7", "--pr", "1", "--json"])
        .output()
        .unwrap();
    assert_eq!(res_ok.status.code(), Some(0));
    let rv: Value = serde_json::from_slice(&res_ok.stdout).unwrap();
    assert_eq!(rv["record_written"], true);
    assert_eq!(rv["claim_released"], true);
    assert_eq!(rv["state"], "closed");

    let comments_raw = fs::read_to_string(data.join("comments/example__demo__7.json")).unwrap();
    assert!(comments_raw.contains(RECORD_MARK));
}
