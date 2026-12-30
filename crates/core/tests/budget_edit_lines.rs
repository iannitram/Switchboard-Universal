//! The pool edit ledger is appended to through `line_file`.

use serde_json::Value;
use std::path::{Path, PathBuf};
use switchboard_core::budget::{save_edit, PoolEdit};
use switchboard_core::clock::FixedClock;
use switchboard_core::fleet::FleetBridge;
use switchboard_core::CoreError;

const CONFIG: &str = r#"{
  "pools": {
    "deepseek": { "kind": "fixed-period", "cap_usd": 10 }
  }
}
"#;

fn root(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("sb-bud2-lines-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let fleet = root.join("tools").join("fleet");
    std::fs::create_dir_all(&fleet).unwrap();
    std::fs::create_dir_all(root.join("answers")).unwrap();
    let stub = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fleet-stub");
    std::fs::copy(stub.join("tools/fleet/fleet.py"), fleet.join("fleet.py")).unwrap();
    std::fs::copy(
        stub.join("answers/budget.json"),
        root.join("answers/budget.json"),
    )
    .unwrap();
    std::fs::write(fleet.join("config.json"), CONFIG).unwrap();
    root
}

fn edit(root: &Path, log: &Path, cap: f64) -> Result<(), CoreError> {
    let edit = PoolEdit {
        pool: "deepseek".into(),
        cap: Some(cap),
        ..PoolEdit::default()
    };
    save_edit(&FleetBridge::new(root), &edit, log, &FixedClock::at(1)).map(|_| ())
}

/// The whole error text when `log` cannot be opened to append: its path and the system's reason,
/// with no word of an edit to take back.
fn refusal(log: &Path) -> String {
    let e = std::fs::OpenOptions::new()
        .append(true)
        .open(log)
        .unwrap_err();
    format!("{}: {e}", log.display())
}

fn io_text(err: CoreError) -> String {
    match err {
        CoreError::Io(text) => text,
        other => panic!("not an Io error: {other:?}"),
    }
}

#[test]
fn two_edits_leave_two_json_lines() {
    let r = root("two");
    let log = r.join("app").join("pool-edits.jsonl");
    edit(&r, &log, 11.0).unwrap();
    edit(&r, &log, 12.0).unwrap();
    let text = std::fs::read_to_string(&log).unwrap();
    assert!(text.ends_with('\n'), "{text:?}");
    let rows: Vec<Value> = text
        .split_terminator('\n')
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(rows.len(), 2, "{text:?}");
    assert!(rows.iter().all(Value::is_object));
    assert_eq!(rows[0]["set"]["cap_usd"].as_f64(), Some(11.0));
    assert_eq!(rows[1]["set"]["cap_usd"].as_f64(), Some(12.0));
}

#[test]
fn a_folder_in_the_ledgers_place_fails_the_edit_and_leaves_config() {
    let r = root("blocked");
    let log = r.join("pool-edits.jsonl");
    std::fs::create_dir(&log).unwrap();
    let err = edit(&r, &log, 11.0).unwrap_err();
    assert_eq!(io_text(err), refusal(&log));
    assert_eq!(
        std::fs::read_to_string(r.join("tools/fleet/config.json")).unwrap(),
        CONFIG
    );
    assert!(log.is_dir());
}

#[test]
fn a_read_only_ledger_fails_the_edit_and_nothing_is_left_to_take_back() {
    let r = root("read-only");
    let log = r.join("pool-edits.jsonl");
    std::fs::write(&log, "{}\n").unwrap();
    let writable = std::fs::metadata(&log).unwrap().permissions();
    let mut read_only = writable.clone();
    read_only.set_readonly(true);
    std::fs::set_permissions(&log, read_only).unwrap();
    let want = refusal(&log);
    let err = edit(&r, &log, 11.0).unwrap_err();
    std::fs::set_permissions(&log, writable).unwrap();
    assert_eq!(io_text(err), want);
    assert_eq!(std::fs::read_to_string(&log).unwrap(), "{}\n");
    assert_eq!(
        std::fs::read_to_string(r.join("tools/fleet/config.json")).unwrap(),
        CONFIG
    );
}
