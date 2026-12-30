//! Wave 23 integration tests: `switchboard roadmap {lint,units,wire,drift} [--json]`.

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
        let dir = std::env::temp_dir().join(format!(
            "sb-roadmap-faces-{label}-{}-{n}",
            std::process::id()
        ));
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

fn write_file(path: &Path, text: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create parent");
    }
    fs::write(path, text).expect("write file");
}

fn valid_roadmap() -> &'static str {
    "# Roadmap: Demo\n\n\
Updated: 2026-12-30\n\n\
features:\n\
- core: Core engine (release: 1.0)\n\
- runner: Step runner (release: after-1.0)\n\n\
nodes:\n\
- n1: First node (feature: core, type: build, size: easy, after: none)\n\
- n2: Second node (feature: runner, type: task, size: hard, after: n1)\n\n\
unspecified:\n"
}

fn seed_clone(clone: &Path) {
    write_file(&clone.join("ROADMAP.md"), valid_roadmap());
    let spec_n1 = json!({
        "id": "n1",
        "what": "Build first node",
        "expectations": ["it compiles"],
        "files_allowed": ["src/lib.rs"],
        "test_files": ["tests/n1.rs"],
        "verify": [{"name": "test", "cmd": "cargo test"}],
        "code_map_entries": ["src/lib.rs"]
    });
    let spec_n2 = json!({
        "id": "n2",
        "what": "Run second node",
        "expectations": ["done"]
    });
    write_file(
        &clone.join("roadmap/nodes/n1.json"),
        &serde_json::to_string_pretty(&spec_n1).unwrap(),
    );
    write_file(
        &clone.join("roadmap/nodes/n2.json"),
        &serde_json::to_string_pretty(&spec_n2).unwrap(),
    );
}

#[test]
fn roadmap_lint_usage_and_clean_clone() {
    let bad = bin()
        .args(["roadmap", "lint", "--json"])
        .output()
        .expect("run");
    assert_eq!(bad.status.code(), Some(2));
    let err_json: Value = serde_json::from_slice(&bad.stdout).expect("error json");
    assert_eq!(err_json["error"]["code"], "usage");

    let bad_flag = bin()
        .args(["roadmap", "lint", "--unknown", "."])
        .output()
        .expect("run");
    assert_eq!(bad_flag.status.code(), Some(2));

    let tmp = TempDir::new("lint");
    let clone = tmp.path().join("demo");
    seed_clone(&clone);

    let ok = bin()
        .args(["roadmap", "lint", clone.to_str().unwrap(), "--json"])
        .output()
        .expect("run");
    assert_eq!(ok.status.code(), Some(0));
    let v: Value = serde_json::from_slice(&ok.stdout).expect("lint json");
    assert_eq!(v["ok"], true);
    assert_eq!(v["nodes"], 2);
    assert_eq!(v["errors"], json!([]));
}

#[test]
fn roadmap_units_enriches_size_and_milestone_and_writes_batch() {
    let tmp = TempDir::new("units");
    let clone = tmp.path().join("demo");
    let data = tmp.path().join("data");
    let batch = tmp.path().join("out/units.json");
    seed_clone(&clone);
    fs::create_dir_all(&data).unwrap();

    let out = bin()
        .env("SWITCHBOARD_DATA", &data)
        .args([
            "roadmap",
            "units",
            clone.to_str().unwrap(),
            "--repo",
            "example/demo",
            "--out",
            batch.to_str().unwrap(),
            "--json",
        ])
        .output()
        .expect("run");
    assert_eq!(
        out.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v: Value = serde_json::from_slice(&out.stdout).expect("units json");
    assert_eq!(v["repo"], "example/demo");
    assert_eq!(v["to_create"], 2);

    let saved: Vec<Value> =
        serde_json::from_str(&fs::read_to_string(&batch).expect("batch exists")).unwrap();
    assert_eq!(saved.len(), 2);
    let labels_0: Vec<&str> = saved[0]["labels"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert!(labels_0.contains(&"node:n1"));
    assert!(labels_0.contains(&"type:build"));
    assert!(labels_0.contains(&"feature:core"));
    assert!(labels_0.contains(&"size:easy"));
    assert_eq!(saved[0]["milestone"], "1.0");

    let labels_1: Vec<&str> = saved[1]["labels"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert!(labels_1.contains(&"node:n2"));
    assert!(labels_1.contains(&"type:task"));
    assert!(labels_1.contains(&"feature:runner"));
    assert!(labels_1.contains(&"size:hard"));
    assert_eq!(saved[1]["milestone"], "After 1.0");
}

#[test]
fn roadmap_wire_and_drift_read_snapshot_and_links() {
    let tmp = TempDir::new("wire-drift");
    let clone = tmp.path().join("demo");
    let data = tmp.path().join("data");
    seed_clone(&clone);

    let snap = RepoSnapshot {
        repo: "example/demo".to_string(),
        issues: vec![
            Issue {
                number: 10,
                title: "First node".to_string(),
                state: "open".to_string(),
                labels: vec![
                    "node:n1".to_string(),
                    "type:build".to_string(),
                    "feature:core".to_string(),
                    "size:easy".to_string(),
                ],
                milestone: Some("1.0".to_string()),
                body: String::new(),
                closed_by_pr: None,
            },
            Issue {
                number: 11,
                title: "Second node".to_string(),
                state: "open".to_string(),
                labels: vec![
                    "node:n2".to_string(),
                    "type:task".to_string(),
                    "feature:runner".to_string(),
                    "size:hard".to_string(),
                ],
                milestone: Some("After 1.0".to_string()),
                body: String::new(),
                closed_by_pr: None,
            },
        ],
        ..Default::default()
    };
    SnapshotStore::new(&data).save(&snap).expect("save snap");

    // Before wiring: 1 missing link (11 blocked by 10).
    let wire1 = bin()
        .env("SWITCHBOARD_DATA", &data)
        .args([
            "roadmap",
            "wire",
            "example/demo",
            "--clone",
            clone.to_str().unwrap(),
            "--json",
        ])
        .output()
        .expect("run");
    assert_eq!(wire1.status.code(), Some(0));
    let w1: Value = serde_json::from_slice(&wire1.stdout).unwrap();
    assert_eq!(w1["missing_links"], 1);
    assert_eq!(w1["extra_links"], 0);
    assert_eq!(w1["links"], json!([{ "blocked": 11, "blocker": 10 }]));

    // Seed link (11, 10): missing_links == 0 and extra_links == 0.
    write_file(&data.join("links/example__demo.json"), "[[11, 10]]");
    let wire2 = bin()
        .env("SWITCHBOARD_DATA", &data)
        .args([
            "roadmap",
            "wire",
            "demo",
            "--clone",
            clone.to_str().unwrap(),
            "--json",
        ])
        .output()
        .expect("run");
    assert_eq!(wire2.status.code(), Some(0));
    let w2: Value = serde_json::from_slice(&wire2.stdout).unwrap();
    assert_eq!(w2["missing_links"], 0);
    assert_eq!(w2["extra_links"], 0);

    // Drift clean on 2026-12-30, stale 30 days later.
    let drift_clean = bin()
        .env("SWITCHBOARD_DATA", &data)
        .args([
            "roadmap",
            "drift",
            "example/demo",
            "--clone",
            clone.to_str().unwrap(),
            "--today",
            "2026-12-30",
            "--json",
        ])
        .output()
        .expect("run");
    assert_eq!(drift_clean.status.code(), Some(0));
    let dc: Value = serde_json::from_slice(&drift_clean.stdout).unwrap();
    assert_eq!(dc["items"], json!([]));

    let drift_stale = bin()
        .env("SWITCHBOARD_DATA", &data)
        .args([
            "roadmap",
            "drift",
            "example/demo",
            "--clone",
            clone.to_str().unwrap(),
            "--today",
            "2027-02-01",
            "--json",
        ])
        .output()
        .expect("run");
    assert_eq!(drift_stale.status.code(), Some(0));
    let ds: Value = serde_json::from_slice(&drift_stale.stdout).unwrap();
    assert!(!ds["items"].as_array().unwrap().is_empty());
}
