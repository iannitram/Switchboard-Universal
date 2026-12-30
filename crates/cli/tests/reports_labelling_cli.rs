//! REP-1, FD-2, FD-11: `switchboard reports` shows threadless labelling costs and warns on stderr.

use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use switchboard_core::frontdoor::label_costs;
use switchboard_core::frontdoor::labeller::LabelSpent;

const CARDS: &str = r#"[
  {"id": "job-a1", "title": "Add the settings screen", "repo": "owner/app-a", "outcome": "passed", "lane": "qwen", "model": "qwen3-coder", "at": "2026-11-06T13:00:43-07:00"},
  {"id": "job-a2", "title": "Fix the sync retry", "repo": "owner/app-a", "outcome": "failed", "failure_mode": "tests", "lane": "gemini", "model": "gemini-2.5-pro", "at": "2026-11-05T09:00:00-07:00"}
]"#;

fn stub_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../core/tests/fixtures/fleet-stub")
}

fn reports_data(name: &str) -> PathBuf {
    let data = std::env::temp_dir().join(format!("sb-rlabel-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    let done = data.join("fleet-state").join("jobs").join("done");
    std::fs::create_dir_all(&done).unwrap();
    for card in serde_json::from_str::<Vec<Value>>(CARDS).unwrap() {
        std::fs::write(
            done.join(format!("{}.json", card["id"].as_str().unwrap())),
            card.to_string(),
        )
        .unwrap();
    }
    data
}

fn switchboard(argv: &[&str], data: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_switchboard"))
        .args(argv)
        .env("SWITCHBOARD_DATA", data)
        .env("SWITCHBOARD_STATE", data)
        .env("FLEET_STATE_DIR", data.join("fleet-state"))
        .env("SWITCHBOARD_PIPELINE", stub_root())
        .env_remove("FLEET_ROOT")
        .env_remove("FLEET_STUB_EXIT")
        .env_remove("FLEET_STUB_STDERR")
        .env_remove("FLEET_STUB_BADJSON")
        .output()
        .expect("run switchboard")
}

fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}
fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

#[test]
fn reports_shows_labelling_costs_in_json_and_text() {
    let data = reports_data("show");
    let spent = LabelSpent {
        service: "gemini".to_string(),
        model: "gemini-small".to_string(),
        tokens_in: Some(12),
        tokens_out: Some(3),
        cost_usd: Some(0.0025),
    };
    label_costs::record(&data, &spent, 100).unwrap();
    let j = switchboard(&["reports", "--json"], &data);
    assert_eq!(j.status.code(), Some(0), "stderr: {}", stderr(&j));
    let list: Vec<Value> = serde_json::from_str(&stdout(&j)).unwrap();
    assert_eq!(
        list.iter().find(|r| r["id"] == "labelling").unwrap()["cost"]["usd"],
        0.0025
    );
    let t = switchboard(&["reports"], &data);
    assert_eq!(t.status.code(), Some(0), "stderr: {}", stderr(&t));
    assert!(
        stdout(&t).contains("Labelling calls not on a chat thread | not recorded | not recorded")
    );
}

#[test]
fn reports_warns_on_stderr_when_labelling_costs_file_is_damaged() {
    let data = reports_data("damaged");
    std::fs::write(label_costs::path(&data), "not a row\n").unwrap();
    let out = switchboard(&["reports"], &data);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
    assert!(stdout(&out).contains("Add the settings screen"));
    let err = stderr(&out);
    let lines: Vec<&str> = err.lines().collect();
    assert_eq!(lines.len(), 1, "{err}");
    assert!(
        lines[0].starts_with("switchboard reports: labelling costs: ")
            && lines[0].ends_with("; left out"),
        "{err}"
    );
}
