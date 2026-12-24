//! The Budget read model (`read::budget`): the answer and its warnings. The fleet bridge is the
//! stub pipeline, and `CLAUDE_CONFIG_DIR` names a temp folder for the session logs.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use switchboard_core::clock::SystemClock;
use switchboard_core::fleet::FleetBridge;
use switchboard_core::read::budget::{load, refresh};

/// The two tests set `CLAUDE_CONFIG_DIR`, one at a time.
static ENV: Mutex<()> = Mutex::new(());

fn stub() -> FleetBridge {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fleet-stub");
    FleetBridge::with_root(&root)
}

/// A Claude config folder with an empty `projects` folder, set as `CLAUDE_CONFIG_DIR`.
fn projects(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sb-readb-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    let projects = d.join("projects");
    std::fs::create_dir_all(&projects).unwrap();
    std::env::set_var("CLAUDE_CONFIG_DIR", &d);
    projects
}

#[test]
fn the_answer_serializes_with_rows_claude_and_empty_warnings() {
    let _env = ENV.lock().unwrap_or_else(|p| p.into_inner());
    projects("keys");
    for answer in [
        load(&stub(), &SystemClock).unwrap(),
        refresh(&stub(), &SystemClock).unwrap(),
    ] {
        let value = serde_json::to_value(answer).unwrap();
        let mut keys: Vec<&String> = value.as_object().unwrap().keys().collect();
        keys.sort();
        assert_eq!(keys, ["claude", "rows", "warnings"]);
        assert_eq!(value["warnings"], serde_json::json!([]));
        assert!(!value["rows"].as_array().unwrap().is_empty());
        assert_eq!(value["claude"]["reading_age_min"], 65);
    }
}

/// A `.jsonl` link to a folder is listed as a session log and does not read.
#[cfg(unix)]
#[test]
fn a_session_log_that_cannot_be_read_is_still_an_error() {
    let _env = ENV.lock().unwrap_or_else(|p| p.into_inner());
    let projects = projects("unreadable");
    let log = projects.join("bad.jsonl");
    std::os::unix::fs::symlink(&projects, &log).unwrap();

    match load(&stub(), &SystemClock) {
        Err(switchboard_core::CoreError::Io(why)) => {
            assert!(why.contains(&log.display().to_string()), "{why}")
        }
        other => panic!("expected an io error, got {other:?}"),
    }
}
