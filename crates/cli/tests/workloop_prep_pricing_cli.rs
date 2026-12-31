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

fn write_json(path: &PathBuf, value: &Value) {
    fs::write(path, serde_json::to_string_pretty(value).unwrap()).unwrap();
}

fn sample_prep_input(issue: u64, size: &str) -> Value {
    json!({
        "repo": "org/alpha",
        "issue": issue,
        "title": format!("Prep task {issue}"),
        "size": size,
        "problem": "Implement the requested module cleanly.",
        "acceptance": ["Unit tests pass", "CLI outputs valid JSON"],
        "context_notes": ["Keep pure core rules separate"]
    })
}

fn sample_node_spec(id: &str, allowed: &[&str], tests: &[&str], code_map: &[&str]) -> Value {
    json!({
        "id": id,
        "what": format!("Spec for {id}"),
        "expectations": ["Follow workspace conventions"],
        "files_allowed": allowed,
        "test_files": tests,
        "verify": [
            {
                "name": "unit",
                "cmd": "cargo test"
            }
        ],
        "code_map_entries": code_map
    })
}

#[test]
fn workloop_prep_json_compiles_valid_node_and_respects_disjoint_siblings() {
    let dir = temp_dir("sw-wl-prep-ok");
    let nodes_dir = dir.join("roadmap").join("nodes");
    fs::create_dir_all(&nodes_dir).unwrap();

    let node_a = sample_node_spec(
        "node-a",
        &["crates/core/src/alpha.rs"],
        &["crates/core/tests/alpha.rs"],
        &["crates/core/src/alpha.rs"],
    );
    let node_b = sample_node_spec(
        "node-b",
        &["crates/core/src/beta.rs"],
        &["crates/core/tests/beta.rs"],
        &["crates/core/src/beta.rs"],
    );
    write_json(&nodes_dir.join("node-a.json"), &node_a);
    write_json(&nodes_dir.join("node-b.json"), &node_b);

    let input_path = dir.join("input.json");
    write_json(&input_path, &sample_prep_input(10, "easy"));

    let out = bin()
        .args([
            "workloop",
            "prep",
            "--clone",
            dir.to_str().unwrap(),
            "--node",
            "node-a",
            "--input",
            input_path.to_str().unwrap(),
            "--other-nodes",
            "node-b",
            "--window",
            "32768",
            "--share-pct",
            "50",
            "--json",
        ])
        .output()
        .expect("run workloop prep --json");

    assert_eq!(out.status.code(), Some(0));
    let v: Value = serde_json::from_slice(&out.stdout).expect("parse prep json");
    assert_eq!(v["spec"]["node_id"], "node-a");
    assert_eq!(v["spec"]["issue"], 10);
    assert_eq!(v["readiness"]["level"], "ready_local");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn workloop_prep_text_mode_prints_summary() {
    let dir = temp_dir("sw-wl-prep-text");
    let nodes_dir = dir.join("roadmap").join("nodes");
    fs::create_dir_all(&nodes_dir).unwrap();

    write_json(
        &nodes_dir.join("node-t.json"),
        &sample_node_spec(
            "node-t",
            &["crates/core/src/t.rs"],
            &["crates/core/tests/t.rs"],
            &["crates/core/src/t.rs"],
        ),
    );
    let input_path = dir.join("input.json");
    write_json(&input_path, &sample_prep_input(11, "medium"));

    let out = bin()
        .args([
            "workloop",
            "prep",
            "--clone",
            dir.to_str().unwrap(),
            "--node",
            "node-t",
            "--input",
            input_path.to_str().unwrap(),
        ])
        .output()
        .expect("run workloop prep text");

    assert_eq!(out.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("org/alpha#11"));
    assert!(stdout.contains("ReadyLocal"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn workloop_prep_refuses_overlapping_sibling_fences_with_exit_1() {
    let dir = temp_dir("sw-wl-prep-overlap");
    let nodes_dir = dir.join("roadmap").join("nodes");
    fs::create_dir_all(&nodes_dir).unwrap();

    write_json(
        &nodes_dir.join("node-a.json"),
        &sample_node_spec(
            "node-a",
            &["crates/core/src/shared.rs"],
            &["crates/core/tests/a.rs"],
            &["crates/core/src/shared.rs"],
        ),
    );
    write_json(
        &nodes_dir.join("node-b.json"),
        &sample_node_spec(
            "node-b",
            &["crates/core/src/shared.rs"],
            &["crates/core/tests/b.rs"],
            &["crates/core/src/shared.rs"],
        ),
    );
    let input_path = dir.join("input.json");
    write_json(&input_path, &sample_prep_input(12, "easy"));

    let out = bin()
        .args([
            "workloop",
            "prep",
            "--clone",
            dir.to_str().unwrap(),
            "--node",
            "node-a",
            "--input",
            input_path.to_str().unwrap(),
            "--other-nodes",
            "node-b",
            "--json",
        ])
        .output()
        .expect("run workloop prep overlap");

    assert_eq!(out.status.code(), Some(1));
    let v: Value = serde_json::from_slice(&out.stdout).expect("parse error json");
    assert_eq!(v["error"]["code"], "refused");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn workloop_sky_pricing_json_uses_default_and_custom_pricing() {
    let dir = temp_dir("sw-wl-sky-pricing");
    let issues_path = dir.join("issues.json");
    let stars_path = dir.join("stars.json");
    let pricing_path = dir.join("pricing.json");
    let code_map_path = dir.join("code-map.md");

    let issues = json!([
        {
            "number": 1,
            "title": "First star",
            "state": "open",
            "labels": ["size:easy"],
            "milestone": null,
            "body": "",
            "closed_by_pr": null
        },
        {
            "number": 2,
            "title": "Second star",
            "state": "open",
            "labels": ["size:medium"],
            "milestone": null,
            "body": "Blocked by #1",
            "closed_by_pr": null
        }
    ]);
    let stars = json!([
        {
            "repo": "org/alpha",
            "issue": 1,
            "node_id": "s1",
            "title": "First star",
            "size": "easy",
            "brief": "Small task.",
            "files_allowed": ["crates/core/src/a.rs"],
            "locked_test_files": ["crates/core/tests/a.rs"],
            "code_map_modules": ["crates/core/src/a.rs"],
            "checks": [{ "name": "unit", "command": "cargo test", "required_for_good": true }]
        }
    ]);
    let custom_pricing = json!({
        "qwen_hours_easy": 1.0,
        "qwen_hours_medium": 2.0,
        "qwen_hours_hard": 4.0,
        "cloud_usd_easy": 0.5,
        "cloud_usd_medium": 1.5,
        "cloud_usd_hard": 5.0
    });

    write_json(&issues_path, &issues);
    write_json(&stars_path, &stars);
    write_json(&pricing_path, &custom_pricing);
    fs::write(
        &code_map_path,
        "`crates/core/src/a.rs` · present · Alpha module.\n",
    )
    .unwrap();

    let default_out = bin()
        .args([
            "workloop",
            "sky-pricing",
            "--issues",
            issues_path.to_str().unwrap(),
            "--stars",
            stars_path.to_str().unwrap(),
            "--code-map",
            code_map_path.to_str().unwrap(),
            "--json",
        ])
        .output()
        .expect("run sky-pricing default");
    assert_eq!(default_out.status.code(), Some(0));
    let dv: Value = serde_json::from_slice(&default_out.stdout).expect("parse default json");
    assert_eq!(dv["annotations"].as_array().map(|a| a.len()), Some(2));
    assert_eq!(dv["chain_cost"]["local_ready_stars"], 1);
    assert_eq!(dv["chain_cost"]["missing_spec_stars"], 1);

    let custom_out = bin()
        .args([
            "workloop",
            "sky-pricing",
            "--issues",
            issues_path.to_str().unwrap(),
            "--stars",
            stars_path.to_str().unwrap(),
            "--pricing",
            pricing_path.to_str().unwrap(),
            "--window",
            "32768",
            "--json",
        ])
        .output()
        .expect("run sky-pricing custom");
    assert_eq!(custom_out.status.code(), Some(0));
    let cv: Value = serde_json::from_slice(&custom_out.stdout).expect("parse custom json");
    assert_eq!(cv["chain_cost"]["total_qwen_hours"], 1.0);
    assert_eq!(cv["chain_cost"]["paid_fallback_usd"], 1.5);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn workloop_sky_pricing_rejects_negative_pricing_with_exit_1() {
    let dir = temp_dir("sw-wl-sky-neg");
    let issues_path = dir.join("issues.json");
    let stars_path = dir.join("stars.json");
    let pricing_path = dir.join("pricing.json");

    write_json(&issues_path, &json!([]));
    write_json(&stars_path, &json!([]));
    write_json(
        &pricing_path,
        &json!({
            "qwen_hours_easy": -0.5,
            "qwen_hours_medium": 1.0,
            "qwen_hours_hard": 2.0,
            "cloud_usd_easy": 0.1,
            "cloud_usd_medium": 0.5,
            "cloud_usd_hard": 1.0
        }),
    );

    let out = bin()
        .args([
            "workloop",
            "sky-pricing",
            "--issues",
            issues_path.to_str().unwrap(),
            "--stars",
            stars_path.to_str().unwrap(),
            "--pricing",
            pricing_path.to_str().unwrap(),
            "--json",
        ])
        .output()
        .expect("run sky-pricing negative");

    assert_eq!(out.status.code(), Some(1));
    let v: Value = serde_json::from_slice(&out.stdout).expect("parse error json");
    assert_eq!(v["error"]["code"], "refused");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn workloop_prep_and_sky_pricing_usage_errors_exit_2() {
    let dup_flag = bin()
        .args([
            "workloop", "prep", "--clone", "a", "--clone", "b", "--node", "n", "--input", "i.json",
            "--json",
        ])
        .output()
        .expect("run duplicate flag");
    assert_eq!(dup_flag.status.code(), Some(2));
    let v: Value = serde_json::from_slice(&dup_flag.stdout).unwrap();
    assert!(v.get("error").is_some());

    let bad_role = bin()
        .args([
            "--role",
            "not-a-role",
            "workloop",
            "sky-pricing",
            "--issues",
            "i.json",
            "--stars",
            "s.json",
            "--json",
        ])
        .output()
        .expect("run invalid role");
    assert_eq!(bad_role.status.code(), Some(2));
    let rv: Value = serde_json::from_slice(&bad_role.stdout).unwrap();
    assert!(rv.get("error").is_some());

    let missing_issues = bin()
        .args(["workloop", "sky-pricing", "--stars", "s.json", "--json"])
        .output()
        .expect("run missing --issues");
    assert_eq!(missing_issues.status.code(), Some(2));
}

#[test]
fn carbon_workloop_prep_rejects_node_id_path_traversal() {
    let dir = temp_dir("sw-wl-prep-traversal");
    let nodes_dir = dir.join("roadmap").join("nodes");
    fs::create_dir_all(&nodes_dir).unwrap();
    let secret_spec = dir.join("outside.json");
    write_json(
        &secret_spec,
        &sample_node_spec(
            "outside",
            &["crates/core/src/a.rs"],
            &["crates/core/tests/a.rs"],
            &["crates/core/src/a.rs"],
        ),
    );
    let input_path = dir.join("input.json");
    write_json(&input_path, &sample_prep_input(99, "easy"));

    let out = bin()
        .args([
            "workloop",
            "prep",
            "--clone",
            dir.to_str().unwrap(),
            "--node",
            "../../outside",
            "--input",
            input_path.to_str().unwrap(),
            "--json",
        ])
        .output()
        .expect("run workloop prep traversal");

    assert_eq!(out.status.code(), Some(1));
    let v: Value = serde_json::from_slice(&out.stdout).expect("parse error json");
    assert_eq!(v["error"]["code"], "refused");
    let _ = fs::remove_dir_all(&dir);
}
