use serde_json::Value;
use std::path::PathBuf;
use switchboard_core::github::live;
use switchboard_core::sky::model::PRIORITY_FILE;
use switchboard_core::sky::priority::{is_stale, parse, read, write};
use switchboard_core::{waiting, CoreError};

const DAY: i64 = 86_400;
const NOW: i64 = 1_700_000_000;

fn temp_dir(tag: &str) -> PathBuf {
    let n = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let d = std::env::temp_dir().join(format!("sb-pw-{tag}-{}-{n}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}
fn s(xs: &[&str]) -> Vec<String> {
    xs.iter().map(|x| (*x).to_string()).collect()
}

#[test]
fn write_stores_picked_rfc3339_json_and_parses_back() {
    let data = temp_dir("write");
    let order = s(&["a/one", "b/two"]);
    let wrote = write(&data, &order, NOW).unwrap();
    assert_eq!(
        (wrote.updated_at, &wrote.order, wrote.picked),
        (NOW, &order, true)
    );
    let text = std::fs::read_to_string(data.join(PRIORITY_FILE)).unwrap();
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        (v["updated_at"].as_str(), v["picked"].as_bool()),
        (Some("2023-11-14T22:13:20Z"), Some(true))
    );
    assert_eq!(parse(&text).unwrap(), wrote);
    assert_eq!(&live::repos(&data).unwrap()[..2], &["a/one", "b/two"]);
    std::fs::remove_dir_all(&data).unwrap();
}

#[test]
fn read_is_none_when_missing_and_returns_written_copy() {
    let data = temp_dir("read");
    assert_eq!(read(&data).unwrap(), None);
    let wrote = write(&data, &s(&["a/one"]), NOW).unwrap();
    assert_eq!(read(&data).unwrap(), Some(wrote));
    std::fs::remove_dir_all(&data).unwrap();
}

#[test]
fn picked_list_is_never_stale_while_unpicked_copy_is() {
    let dp = temp_dir("picked");
    let picked = write(&dp, &s(&["a/one"]), NOW).unwrap();
    assert!(!is_stale(&picked, NOW + 30 * DAY));
    assert!(waiting::priority_items(&dp, NOW + 30 * DAY).is_empty());
    let du = temp_dir("unpicked");
    std::fs::write(
        du.join(PRIORITY_FILE),
        r#"{"updated_at":"2023-11-14T22:13:20Z","order":["a/one"]}"#,
    )
    .unwrap();
    let items = waiting::priority_items(&du, NOW + 30 * DAY);
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].what, "Refresh the priority copy");
    std::fs::remove_dir_all(&dp).unwrap();
    std::fs::remove_dir_all(&du).unwrap();
}

#[test]
fn parse_treats_missing_false_and_non_bool_picked_as_false() {
    for raw in [
        r#"{"updated_at":"2023-11-14T22:13:20Z","order":[]}"#,
        r#"{"updated_at":"2023-11-14T22:13:20Z","order":[],"picked":false}"#,
        r#"{"updated_at":"2023-11-14T22:13:20Z","order":[],"picked":"yes"}"#,
    ] {
        assert!(!parse(raw).unwrap().picked, "{raw}");
    }
}

#[test]
fn invalid_entries_and_duplicates_are_refused_without_writing() {
    let data = temp_dir("refuse");
    for bad in ["a", "a/b/c", "/b", "a/", "a/b c"] {
        assert!(
            matches!(write(&data, &s(&[bad]), NOW), Err(CoreError::Refused(m)) if m.contains("not owner/name"))
        );
        assert!(!data.join(PRIORITY_FILE).exists());
    }
    write(&data, &s(&["x/y"]), NOW).unwrap();
    let before = std::fs::read_to_string(data.join(PRIORITY_FILE)).unwrap();
    assert!(
        matches!(write(&data, &s(&["a/b", "a/b"]), NOW + 10), Err(CoreError::Refused(m)) if m.contains("listed twice"))
    );
    assert_eq!(
        std::fs::read_to_string(data.join(PRIORITY_FILE)).unwrap(),
        before
    );
    std::fs::remove_dir_all(&data).unwrap();
}

#[test]
fn folder_named_priority_json_returns_io_error_naming_path() {
    let data = temp_dir("io");
    let path = data.join(PRIORITY_FILE);
    std::fs::create_dir_all(&path).unwrap();
    assert!(
        matches!(write(&data, &s(&["a/one"]), NOW), Err(CoreError::Io(m)) if m.contains(&path.display().to_string()))
    );
    std::fs::remove_dir_all(&data).unwrap();
}

#[test]
fn second_write_replaces_first_and_leaves_no_temp_file() {
    let data = temp_dir("replace");
    write(&data, &s(&["a/one"]), NOW).unwrap();
    write(&data, &s(&["b/two"]), NOW + 60).unwrap();
    assert_eq!(read(&data).unwrap().unwrap().order, s(&["b/two"]));
    assert_eq!(std::fs::read_dir(&data).unwrap().count(), 1);
    std::fs::remove_dir_all(&data).unwrap();
}
