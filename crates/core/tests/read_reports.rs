//! The Reports read model (`read::reports`): the reports and the chat threads left out.

use std::path::{Path, PathBuf};

use switchboard_core::fleet::FleetBridge;
use switchboard_core::frontdoor::thread::ThreadStore;
use switchboard_core::joblog::{JobRow, RowSource};
use switchboard_core::read::reports::{load, ReportsRead};
use switchboard_core::reports::Filter;

/// A fresh folder for one test, holding a pipeline checkout, a fleet state with two done cards
/// and an app data folder with one good chat thread.
fn scratch(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sb-readr-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    let done = d.join("state").join("jobs").join("done");
    std::fs::create_dir_all(&done).unwrap();
    std::fs::create_dir_all(d.join("pipeline")).unwrap();
    for (id, outcome) in [("job-a", "passed"), ("job-b", "failed")] {
        std::fs::write(
            done.join(format!("{id}.json")),
            format!(r#"{{"id":"{id}","outcome":"{outcome}"}}"#),
        )
        .unwrap();
    }
    let row = JobRow {
        handoff_id: Some("chat-good".to_string()),
        rating: Some("up".to_string()),
        source: RowSource::Chat,
        ..JobRow::default()
    };
    ThreadStore::new(&d.join("data"))
        .append("chat-good", &row)
        .unwrap();
    d
}

fn read(dir: &Path, data: Option<&Path>, filter: Option<&Filter>) -> ReportsRead {
    let fleet = FleetBridge::with_root(&dir.join("pipeline"));
    load(&fleet, Some(dir.join("state").as_os_str()), data, filter).unwrap()
}

fn ids(read: &ReportsRead) -> Vec<&str> {
    let mut ids: Vec<&str> = read.reports.iter().map(|r| r.id.as_str()).collect();
    ids.sort();
    ids
}

#[test]
fn a_damaged_thread_is_a_warning_and_the_other_reports_are_read() {
    let dir = scratch("damaged");
    let data = dir.join("data");
    std::fs::write(data.join("threads").join("chat-bad.jsonl"), "not a row\n").unwrap();

    let read = read(&dir, Some(&data), None);

    assert_eq!(ids(&read), ["chat-good", "job-a", "job-b"]);
    let warnings = read.warnings();
    assert_eq!(warnings.len(), 1);
    assert_eq!(warnings[0].file, "chat thread chat-bad");
    assert_eq!(warnings[0].reason, read.threads[0].reason);
    assert!(warnings[0].reason.contains("line 1"));
}

#[test]
fn a_store_that_cannot_be_listed_is_named_as_the_store() {
    let dir = scratch("store");
    let data = dir.join("data");
    std::fs::remove_dir_all(data.join("threads")).unwrap();
    std::fs::write(data.join("threads"), "not a folder").unwrap();

    let warnings = read(&dir, Some(&data), None).warnings();

    assert_eq!(warnings.len(), 1);
    assert_eq!(warnings[0].file, "chat thread store");
    assert!(warnings[0].reason.contains("threads"));
}

#[test]
fn no_data_folder_gives_the_reports_and_no_warnings() {
    let dir = scratch("nodata");
    let read = read(&dir, None, None);
    assert_eq!(ids(&read), ["job-a", "job-b"]);
    assert!(read.warnings().is_empty());
}

#[test]
fn the_filter_narrows_the_reports() {
    let dir = scratch("filter");
    let filter = Filter {
        outcome: Some("failed".to_string()),
        ..Filter::default()
    };
    let read = read(&dir, Some(&dir.join("data")), Some(&filter));
    assert_eq!(ids(&read), ["job-b"]);
}
