//! Locked tests for #569 (FD-3: `switchboard queued` lists the asks held for the user to send).
//! The built binary runs against a data folder seeded through the core; nothing is sent.

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use switchboard_core::frontdoor::thread::ThreadStore;
use switchboard_core::joblog::JobRow;

fn folder(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sb-queued-cli-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn run(argv: &[&str], data: &Path) -> Output {
    let config = data.join("config");
    Command::new(env!("CARGO_BIN_EXE_switchboard"))
        .args(argv)
        .current_dir(data)
        .env("SWITCHBOARD_DATA", data)
        .env("SWITCHBOARD_CONFIG", &config)
        .env("SWITCHBOARD_STATE", data.join("no-state"))
        .env("SWITCHBOARD_PIPELINE", data.join("no-pipeline"))
        .env("FLEET_MACHINE", "test-box")
        .env_remove("FLEET_ROOT")
        .env_remove("FLEET_STATE_DIR")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .expect("run switchboard")
}

fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// A user turn marked queued, as the front door stores a held ask.
fn held(handoff: &str, kind: Option<&str>, text: &str) -> JobRow {
    JobRow {
        role: Some("user".into()),
        kind: kind.map(str::to_string),
        text: Some(text.into()),
        handoff_id: Some(handoff.into()),
        outcome: Some("queued".into()),
        ..JobRow::default()
    }
}

#[test]
fn a_held_ask_is_listed_with_its_id_kind_and_text() {
    let data = folder("listed");
    ThreadStore::new(&data)
        .append(
            "t-held",
            &held("t-held", Some("quick-lookup"), "what is a monad"),
        )
        .unwrap();
    let out = run(&["queued"], &data);
    assert_eq!(out.status.code(), Some(0), "{:?}", out);
    assert_eq!(stdout(&out), "t-held | quick-lookup | what is a monad\n");
}

#[test]
fn a_held_ask_with_no_kind_shows_a_dash() {
    let data = folder("no-kind");
    ThreadStore::new(&data)
        .append("t-nokind", &held("t-nokind", None, "hello"))
        .unwrap();
    let out = run(&["queued"], &data);
    assert_eq!(stdout(&out), "t-nokind | - | hello\n");
}

#[test]
fn json_gives_the_same_as_a_list_of_one_object() {
    let data = folder("json");
    ThreadStore::new(&data)
        .append(
            "t-json",
            &held("t-json", Some("quick-lookup"), "what is a monad"),
        )
        .unwrap();
    let out = run(&["--json", "queued"], &data);
    assert_eq!(out.status.code(), Some(0), "{:?}", out);
    let value: serde_json::Value = serde_json::from_str(&stdout(&out)).unwrap();
    assert_eq!(
        value,
        serde_json::json!([
            { "handoff_id": "t-json", "kind": "quick-lookup", "text": "what is a monad" }
        ])
    );
}

#[test]
fn an_answered_ask_is_not_listed() {
    let data = folder("answered");
    let store = ThreadStore::new(&data);
    store
        .append(
            "t-done",
            &held("t-done", Some("quick-lookup"), "what is a monad"),
        )
        .unwrap();
    store
        .append(
            "t-done",
            &JobRow {
                role: Some("assistant".into()),
                handoff_id: Some("t-done".into()),
                text: Some("A monad is a monoid.".into()),
                ..JobRow::default()
            },
        )
        .unwrap();
    let out = run(&["queued"], &data);
    assert_eq!(out.status.code(), Some(0), "{:?}", out);
    assert_eq!(stdout(&out), "No asks are held.\n");
}

#[test]
fn with_none_held_the_output_says_so_and_exits_0() {
    let data = folder("none");
    let out = run(&["queued"], &data);
    assert_eq!(out.status.code(), Some(0), "{:?}", out);
    assert_eq!(stdout(&out), "No asks are held.\n");
}

#[test]
fn queued_takes_no_other_words() {
    let data = folder("extra");
    let out = run(&["queued", "extra"], &data);
    assert_eq!(out.status.code(), Some(2), "{:?}", out);
    assert!(stdout(&out).is_empty());
}

#[test]
fn a_held_ask_cannot_forge_a_line_or_drive_the_terminal() {
    let data = folder("escapes");
    let text = "one\nt-fake | x | two\u{1b}[2J";
    ThreadStore::new(&data)
        .append("t-esc", &held("t-esc", Some("a\tb"), text))
        .unwrap();
    let out = run(&["queued"], &data);
    assert_eq!(
        stdout(&out),
        "t-esc | a\\tb | one\\nt-fake | x | two\\u{1b}[2J\n"
    );
    let out = run(&["queued", "--json"], &data);
    let value: serde_json::Value = serde_json::from_str(&stdout(&out)).unwrap();
    assert_eq!(value[0]["text"], text, "--json keeps the text as it is");
}

#[test]
fn a_thread_that_does_not_read_is_a_failure_not_an_empty_list() {
    let data = folder("damaged");
    let store = ThreadStore::new(&data);
    store
        .append("t-bad", &held("t-bad", None, "hello"))
        .unwrap();
    let file = data.join("threads").join("t-bad.jsonl");
    std::fs::write(&file, "not json\n").unwrap();
    let out = run(&["queued", "--json"], &data);
    assert_eq!(out.status.code(), Some(1), "{:?}", out);
    let value: serde_json::Value = serde_json::from_str(&stdout(&out)).unwrap();
    assert!(value["error"]["message"].is_string(), "{value}");
}
