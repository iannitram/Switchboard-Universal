use std::fs;
use std::path::{Path, PathBuf};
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

fn write_json(path: &Path, value: &Value) {
    fs::write(path, serde_json::to_string_pretty(value).unwrap()).unwrap();
}

#[test]
fn sky_universe_bodies_classifies_snapshots_json() {
    let dir = temp_dir("sw-sky-univ-bodies");
    let snaps_path = dir.join("snaps.json");
    write_json(
        &snaps_path,
        &json!([
            {
                "repo": "org/alpha",
                "read_at": 100,
                "archived": false,
                "issues": [],
                "pulls": [],
                "milestones": [],
                "labels": [],
                "roadmap_md": "Updated: 2026-12-31\nStage: spec\n",
                "code_map_md": "",
                "partial": []
            },
            {
                "repo": "org/legacy",
                "read_at": 100,
                "archived": true,
                "issues": [],
                "pulls": [],
                "milestones": [],
                "labels": [],
                "roadmap_md": "",
                "code_map_md": "",
                "partial": []
            }
        ]),
    );

    let out = bin()
        .args([
            "sky-universe",
            "bodies",
            "--snapshots",
            snaps_path.to_str().unwrap(),
            "--json",
        ])
        .output()
        .expect("run sky-universe bodies");
    assert_eq!(out.status.code(), Some(0));
    let v: Value = serde_json::from_slice(&out.stdout).expect("parse bodies json");
    assert_eq!(v["projects"][0]["repo"], "org/alpha");
    assert_eq!(v["projects"][0]["body"], "protostar");
    assert_eq!(v["projects"][1]["repo"], "org/legacy");
    assert_eq!(v["projects"][1]["body"], "remnant_dwarf");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn sky_universe_orbits_and_prompt_packet_json() {
    let dir = temp_dir("sw-sky-univ-orbits");
    let prio_path = dir.join("priority.json");
    let known_path = dir.join("known.json");
    let snap_path = dir.join("snap.json");

    write_json(
        &prio_path,
        &json!({
            "updated_at": "2026-12-31T00:00:00Z",
            "order": ["org/Switchboard-Universal", "org/alpha"],
            "picked": true
        }),
    );
    write_json(&known_path, &json!(["org/alpha", "org/outer-rim"]));

    let orbits_out = bin()
        .args([
            "sky-universe",
            "orbits",
            "--priority",
            prio_path.to_str().unwrap(),
            "--known",
            known_path.to_str().unwrap(),
            "--now",
            "1800000000",
            "--json",
        ])
        .output()
        .expect("run sky-universe orbits");
    assert_eq!(orbits_out.status.code(), Some(0));
    let ov: Value = serde_json::from_slice(&orbits_out.stdout).unwrap();
    assert_eq!(ov["orbits"][0]["is_centre"], true);
    assert_eq!(ov["orbits"][1]["ring"], "inner_core");
    assert_eq!(ov["orbits"][2]["ring"], "outer_rim");

    write_json(
        &snap_path,
        &json!({
            "repo": "org/alpha",
            "read_at": 100,
            "archived": false,
            "issues": [{
                "number": 5,
                "title": "Build galaxy view",
                "state": "open",
                "labels": ["feature:sky"],
                "milestone": "1.0",
                "body": "Orbit layout.",
                "closed_by_pr": null
            }],
            "pulls": [],
            "milestones": [],
            "labels": [],
            "roadmap_md": "Updated: 2026-12-31\n\nfeatures:\n- sky: Sky (release: 1.0)\n",
            "code_map_md": "",
            "partial": []
        }),
    );

    let pkt_out = bin()
        .args([
            "sky-universe",
            "prompt-packet",
            "--snapshot",
            snap_path.to_str().unwrap(),
            "--focus",
            "5",
            "--distance",
            "0.12",
            "--rank",
            "1",
            "--ask",
            "Explain issue 5",
            "--json",
        ])
        .output()
        .expect("run sky-universe prompt-packet");
    assert_eq!(pkt_out.status.code(), Some(0));
    let pv: Value = serde_json::from_slice(&pkt_out.stdout).unwrap();
    assert_eq!(pv["repo"], "org/alpha");
    assert_eq!(pv["focused_issue"], 5);
    let prompt = pv["prompt"].as_str().unwrap();
    assert!(prompt.contains("Explain issue 5"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn carbon_sky_universe_cli_validates_roles_duplicates_and_map_mismatch() {
    let bad_role = bin()
        .args([
            "--role",
            "invalid",
            "sky-universe",
            "orbits",
            "--now",
            "100",
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(bad_role.status.code(), Some(2));

    let dup = bin()
        .args([
            "sky-universe",
            "orbits",
            "--now",
            "100",
            "--now",
            "200",
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(dup.status.code(), Some(2));

    let dir = temp_dir("sw-sky-univ-mismatch");
    let map_path = dir.join("map.json");
    write_json(
        &map_path,
        &json!({
            "org/alpha": {
                "repo": "org/beta",
                "read_at": 1,
                "archived": false,
                "issues": [],
                "pulls": [],
                "milestones": [],
                "labels": []
            }
        }),
    );
    let mismatch = bin()
        .args([
            "sky-universe",
            "bodies",
            "--snapshots",
            map_path.to_str().unwrap(),
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(mismatch.status.code(), Some(1));
    let _ = fs::remove_dir_all(&dir);
}
