//! Wave 26 integration tests: all 14 `switchboard bug` subcommands.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::{json, Value};

static SEQ: AtomicU64 = AtomicU64::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new(label: &str) -> Self {
        let n = SEQ.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("sb-bug-cli-{label}-{}-{n}", std::process::id()));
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

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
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

fn write_file(path: &Path, bytes: impl AsRef<[u8]>) {
    if let Some(p) = path.parent() {
        fs::create_dir_all(p).unwrap();
    }
    fs::write(path, bytes).unwrap();
}

#[test]
fn bug_intake_fix_attempts_park_and_sweep_end_to_end() {
    let tmp = TempDir::new("e2e");
    let data = tmp.path().join("data");
    let inbox = data.join("Bugs");
    let raw_root = data.join("bug-raw");
    let reports_dir = data.join("bug-reports");
    let ledger = data.join("bugs.jsonl");
    let owners_file = tmp.path().join("bug-owners.json");
    let dev = tmp.path().join("dev");
    fs::create_dir_all(&inbox).unwrap();
    fs::create_dir_all(&reports_dir).unwrap();

    write_file(
        &owners_file,
        serde_json::to_string_pretty(&json!({
            "owners": [
                {
                    "app": "AlphaApp",
                    "repo": "example/alpha",
                    "test_cmd": "sh ./run-tests.sh",
                    "test_dir": "tests/*.rs",
                    "lint_cmd": "true",
                    "release_style": "none",
                    "siblings": ["example/beta"]
                }
            ]
        }))
        .unwrap(),
    );

    // 1. Empty inbox scan exits 75.
    let s_empty = bin()
        .env("SWITCHBOARD_DATA", &data)
        .args(["bug", "scan", "--json"])
        .output()
        .unwrap();
    assert_eq!(s_empty.status.code(), Some(75));

    // Drop a zip into Bugs/ and scan again -> exit 0.
    let zip_path = inbox.join("crash-1.zip");
    write_file(&zip_path, b"PK\x03\x04dummy-zip-payload");
    let s_hit = bin()
        .env("SWITCHBOARD_DATA", &data)
        .args(["bug", "scan", "--json"])
        .output()
        .unwrap();
    assert_eq!(s_hit.status.code(), Some(0));
    let sv: Value = serde_json::from_slice(&s_hit.stdout).unwrap();
    let report_id = sv["reports"][0]["id"].as_str().unwrap().to_string();

    // 2. Capture raw zip.
    let cap = bin()
        .env("SWITCHBOARD_DATA", &data)
        .args([
            "bug",
            "capture",
            &report_id,
            "--raw-root",
            raw_root.to_str().unwrap(),
            "--date",
            "2026-12-30",
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(cap.status.code(), Some(0));
    let cap_v: Value = serde_json::from_slice(&cap.stdout).unwrap();
    let raw_copy_dir = cap_v["raw_copy"].as_str().unwrap().to_string();

    // 3. Validate, owner, dedupe, record, archive.
    write_file(
        &reports_dir.join(format!("{report_id}.json")),
        serde_json::to_string_pretty(&json!({
            "id": report_id,
            "source": "drop",
            "app": "AlphaApp",
            "version": "0.1.0",
            "report_class": "bug",
            "symptom": "Crash on empty input",
            "steps": ["open app", "press submit"],
            "error_signature": "ERR_EMPTY_INPUT",
            "severity": "crash",
            "raw_copy": raw_copy_dir
        }))
        .unwrap(),
    );

    let val_out = bin()
        .env("SWITCHBOARD_DATA", &data)
        .args(["bug", "validate", &report_id, "--json"])
        .output()
        .unwrap();
    assert_eq!(val_out.status.code(), Some(0));
    let vv: Value = serde_json::from_slice(&val_out.stdout).unwrap();
    assert_eq!(vv["report_class"], "bug");

    let own_out = bin()
        .env("SWITCHBOARD_DATA", &data)
        .env("SWITCHBOARD_BUG_OWNERS", &owners_file)
        .args(["bug", "owner", &report_id, "--json"])
        .output()
        .unwrap();
    assert_eq!(own_out.status.code(), Some(0));
    let ov: Value = serde_json::from_slice(&own_out.stdout).unwrap();
    assert_eq!(ov["repo"], "example/alpha");

    let ded_out = bin()
        .env("SWITCHBOARD_DATA", &data)
        .env("SWITCHBOARD_BUG_OWNERS", &owners_file)
        .args(["bug", "dedupe", &report_id, "--json"])
        .output()
        .unwrap();
    assert_eq!(ded_out.status.code(), Some(0));
    let dv: Value = serde_json::from_slice(&ded_out.stdout).unwrap();
    assert_eq!(dv["match"], Value::Null);

    let rec_out = bin()
        .env("SWITCHBOARD_DATA", &data)
        .env("SWITCHBOARD_BUG_OWNERS", &owners_file)
        .args(["bug", "record", &report_id, "--issue", "42", "--json"])
        .output()
        .unwrap();
    assert_eq!(rec_out.status.code(), Some(0));
    let rv: Value = serde_json::from_slice(&rec_out.stdout).unwrap();
    assert_eq!(rv["id"], "alpha#42");

    let arch_out = bin()
        .env("SWITCHBOARD_DATA", &data)
        .args([
            "bug",
            "archive",
            &report_id,
            "--date",
            "2026-12-30",
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(arch_out.status.code(), Some(0));
    assert!(!zip_path.exists());

    // 4. `bug next` returns `alpha#42`.
    let next_out = bin()
        .env("SWITCHBOARD_DATA", &data)
        .args(["bug", "next", "--machine", "worker-1", "--json"])
        .output()
        .unwrap();
    assert_eq!(next_out.status.code(), Some(0));
    let nv: Value = serde_json::from_slice(&next_out.stdout).unwrap();
    assert_eq!(nv["bug"], "alpha#42");

    // 5. `bug job` writes repro job first (when status == "open") and fix job when repro is given.
    let alpha_clone = dev.join("alpha");
    fs::create_dir_all(&alpha_clone).unwrap();
    git(&alpha_clone, &["init", "-b", "main"]);
    git(&alpha_clone, &["config", "user.name", "test"]);
    git(
        &alpha_clone,
        &["config", "user.email", "test@users.noreply.github.com"],
    );
    write_file(
        &alpha_clone.join("run-tests.sh"),
        "#!/bin/sh\necho 'ERR_EMPTY_INPUT'\nexit 1\n",
    );
    write_file(
        &alpha_clone.join("src/input.rs"),
        "pub fn parse() { legacy_parse_a(); legacy_parse_b(); }\n",
    );
    write_file(&alpha_clone.join("docs/pitfalls.md"), "# Pitfalls\n");
    write_file(&alpha_clone.join("docs/STATUS.md"), "# Status\n");
    git(&alpha_clone, &["add", "."]);
    git(&alpha_clone, &["commit", "-m", "base"]);
    let base_sha = git(&alpha_clone, &["rev-parse", "HEAD"]);

    let jobs_dir = tmp.path().join("jobs");
    let repro_job = bin()
        .env("SWITCHBOARD_DATA", &data)
        .env("SWITCHBOARD_BUG_OWNERS", &owners_file)
        .args([
            "bug",
            "job",
            "alpha#42",
            "--lane",
            "qwen",
            "--out",
            jobs_dir.to_str().unwrap(),
            "--clone",
            alpha_clone.to_str().unwrap(),
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(repro_job.status.code(), Some(0));
    let rjv: Value = serde_json::from_slice(&repro_job.stdout).unwrap();
    assert_eq!(rjv["stage"], "repro");

    let fix_job = bin()
        .env("SWITCHBOARD_DATA", &data)
        .env("SWITCHBOARD_BUG_OWNERS", &owners_file)
        .args([
            "bug",
            "job",
            "alpha#42",
            "--lane",
            "qwen",
            "--out",
            jobs_dir.to_str().unwrap(),
            "--clone",
            alpha_clone.to_str().unwrap(),
            "--repro-test",
            "tests/bug_alpha_42.rs",
            "--scope",
            "src/*.rs",
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(
        fix_job.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&fix_job.stderr)
    );
    let fjv: Value = serde_json::from_slice(&fix_job.stdout).unwrap();
    assert_eq!(fjv["stage"], "fix");

    // 6. Lesson-check, signature-check, status-row, and sweep across sibling repo.
    git(&alpha_clone, &["checkout", "-b", "fix/alpha-42"]);
    write_file(
        &alpha_clone.join("src/input.rs"),
        "pub fn parse() { checked_parse(); }\n",
    );
    write_file(
        &alpha_clone.join("docs/pitfalls.md"),
        "# Pitfalls\n\nbug: alpha#42 class: empty-input test: tests/bug_alpha_42.rs\nCheck empty input before parsing.\n",
    );
    git(&alpha_clone, &["add", "."]);
    git(&alpha_clone, &["commit", "-m", "fix alpha#42"]);

    let lc = bin()
        .env("SWITCHBOARD_DATA", &data)
        .env("SWITCHBOARD_BUG_OWNERS", &owners_file)
        .args([
            "bug",
            "lesson-check",
            alpha_clone.to_str().unwrap(),
            "--range",
            &format!("{base_sha}..fix/alpha-42"),
            "--bug",
            "alpha#42",
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(lc.status.code(), Some(0));
    let lcv: Value = serde_json::from_slice(&lc.stdout).unwrap();
    assert_eq!(lcv["class_id"], "empty-input");

    let sc = bin()
        .env("SWITCHBOARD_DATA", &data)
        .args([
            "bug",
            "signature-check",
            alpha_clone.to_str().unwrap(),
            "--base",
            &base_sha,
            "--head",
            "fix/alpha-42",
            "--patterns",
            r#"["legacy_parse_a","legacy_parse_b"]"#,
            "--class-id",
            "empty-input",
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(
        sc.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&sc.stderr)
    );

    // Write and verify docs/STATUS.md row.
    let sr_w = bin()
        .env("SWITCHBOARD_DATA", &data)
        .env("SWITCHBOARD_BUG_OWNERS", &owners_file)
        .args([
            "bug",
            "status-row",
            "alpha#42",
            "--clone",
            alpha_clone.to_str().unwrap(),
            "--branch",
            "fix/alpha-42",
            "--area",
            "input parser",
            "--write",
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(sr_w.status.code(), Some(0));

    // Sweep: unknown class exits 75; saved class hits sibling `example/beta` and queues 1 issue.
    let sw_empty = bin()
        .env("SWITCHBOARD_DATA", &data)
        .args(["bug", "sweep", "no-such-class", "--json"])
        .output()
        .unwrap();
    assert_eq!(sw_empty.status.code(), Some(75));

    let beta_clone = dev.join("beta");
    fs::create_dir_all(&beta_clone).unwrap();
    git(&beta_clone, &["init", "-b", "main"]);
    git(&beta_clone, &["config", "user.name", "test"]);
    git(
        &beta_clone,
        &["config", "user.email", "test@users.noreply.github.com"],
    );
    write_file(
        &beta_clone.join("src/lib.rs"),
        "fn f() { legacy_parse_a(); }\n",
    );
    git(&beta_clone, &["add", "."]);
    git(&beta_clone, &["commit", "-m", "beta init"]);

    let sw_hit = bin()
        .env("SWITCHBOARD_DATA", &data)
        .env("SWITCHBOARD_DEV_ROOT", &dev)
        .env("SWITCHBOARD_BUG_OWNERS", &owners_file)
        .args(["bug", "sweep", "empty-input", "--json"])
        .output()
        .unwrap();
    assert_eq!(sw_hit.status.code(), Some(0));
    let swv: Value = serde_json::from_slice(&sw_hit.stdout).unwrap();
    assert_eq!(swv["repos"][0]["repo"], "example/beta");
    assert_eq!(swv["repos"][0]["hits"], 1);
    assert_eq!(swv["queued"].as_array().unwrap().len(), 1);

    // 7. `bug attempts`:
    // (a) `alpha#42` had `--repro-test` persisted via sidecar -> parks with status `parked`.
    // (b) Fresh open `alpha#43` has NO repro test -> parks with status `unreproduced`.
    let d1 = tmp.path().join("try1.diff");
    let d2 = tmp.path().join("try2.diff");
    write_file(&d1, "--- a/x\n+++ b/x\n@@ -1 +1 @@\n-old\n+new\n");
    write_file(&d2, "--- a/x\n+++ b/x\n@@ -1 +1 @@\n-old\n+new\n");

    let att_repro = bin()
        .env("SWITCHBOARD_DATA", &data)
        .args([
            "bug",
            "attempts",
            "alpha#42",
            "--diff-file",
            d1.to_str().unwrap(),
            "--diff-file",
            d2.to_str().unwrap(),
            "--spec",
            repo_root().join("specs/bug-loop.json").to_str().unwrap(),
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(att_repro.status.code(), Some(1));
    let arv: Value = serde_json::from_slice(&att_repro.stdout).unwrap();
    assert_eq!(arv["stop"], "same-diff");
    assert_eq!(arv["status"], "parked");

    let rep2_path = reports_dir.join("rep2.json");
    write_file(
        &rep2_path,
        serde_json::to_string_pretty(&json!({
            "id": "b".repeat(64),
            "source": "issue",
            "app": "AlphaApp",
            "version": "0.1.0",
            "report_class": "bug",
            "symptom": "Unreproduced hang",
            "steps": ["wait"],
            "error_signature": "ERR_HANG",
            "severity": "wrong-result",
            "raw_copy": raw_copy_dir
        }))
        .unwrap(),
    );
    let rec2 = bin()
        .env("SWITCHBOARD_DATA", &data)
        .env("SWITCHBOARD_BUG_OWNERS", &owners_file)
        .args([
            "bug",
            "record",
            rep2_path.to_str().unwrap(),
            "--issue",
            "43",
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(rec2.status.code(), Some(0));

    let att_unrepro = bin()
        .env("SWITCHBOARD_DATA", &data)
        .args([
            "bug",
            "attempts",
            "alpha#43",
            "--diff-file",
            d1.to_str().unwrap(),
            "--diff-file",
            d2.to_str().unwrap(),
            "--spec",
            repo_root().join("specs/bug-loop.json").to_str().unwrap(),
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(att_unrepro.status.code(), Some(1));
    let auv: Value = serde_json::from_slice(&att_unrepro.stdout).unwrap();
    assert_eq!(auv["stop"], "same-diff");
    assert_eq!(auv["status"], "unreproduced");
    let ledger_after = fs::read_to_string(&ledger).unwrap();
    assert!(ledger_after.contains("\"parked\""));
    assert!(ledger_after.contains("\"unreproduced\""));
}
