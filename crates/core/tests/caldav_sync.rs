use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use switchboard_core::caldav::DirectoryCalDav;
use switchboard_core::caldav_sync::{
    complete_caldav_waiting_item, load_waiting_with_caldav, sync_caldav_items, validate_caldav_uid,
};
use switchboard_core::waiting::{CalDav, Source};
use switchboard_core::CoreError;

static TEST_COUNTER: AtomicU64 = AtomicU64::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        let id = TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "switchboard-caldav-sync-{}-{}-{}",
            std::process::id(),
            label,
            id
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("create temp dir");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn write_vtodo(dir: &Path, filename: &str, uid: &str, summary: &str) {
    let ics = format!(
        "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Switchboard//Test//EN\r\n\
         BEGIN:VTODO\r\nUID:{uid}\r\nSUMMARY:{summary}\r\nSTATUS:NEEDS-ACTION\r\n\
         END:VTODO\r\nEND:VCALENDAR\r\n"
    );
    fs::write(dir.join(filename), ics).expect("write vtodo ics");
}

struct StaticCalDav {
    tasks: Vec<(String, String)>,
}

impl CalDav for StaticCalDav {
    fn open_tasks(&self) -> Result<Vec<(String, String)>, CoreError> {
        Ok(self.tasks.clone())
    }

    fn mark_done(&self, _uid: &str) -> Result<(), CoreError> {
        Ok(())
    }
}

#[test]
fn validate_uid_accepts_bare_and_prefixed() {
    assert_eq!(
        validate_caldav_uid("task-alpha").expect("bare uid"),
        "task-alpha"
    );
    assert_eq!(
        validate_caldav_uid("caldav:task-beta").expect("prefixed uid"),
        "task-beta"
    );
}

#[test]
fn validate_uid_refuses_empty_whitespace_control_and_traversal() {
    for bad in [
        "",
        "   ",
        "caldav:",
        "caldav:   ",
        " lead",
        "trail ",
        "caldav: lead",
        "bad\nuid",
        "bad\0uid",
        "dir/file",
        "dir\\file",
        "../escape",
        "caldav:../escape",
        "a..b",
    ] {
        let err = validate_caldav_uid(bad).expect_err("expected refusal");
        assert!(
            matches!(err, CoreError::Refused(_)),
            "expected Refused for {bad:?}, got {err:?}"
        );
    }
}

#[test]
fn negative_timestamp_is_refused_across_entrypoints() {
    let tmp = TempDir::new("neg-ts");
    let store = DirectoryCalDav::new(tmp.path());

    assert!(matches!(
        sync_caldav_items(&store, None, -1),
        Err(CoreError::Refused(_))
    ));
    assert!(matches!(
        load_waiting_with_caldav(tmp.path(), &store, -5),
        Err(CoreError::Refused(_))
    ));
    assert!(matches!(
        complete_caldav_waiting_item(&store, None, "task-1", -10),
        Err(CoreError::Refused(_))
    ));
}

#[test]
fn sync_without_data_dir_reports_all_newly_seen_and_sorts() {
    let tmp = TempDir::new("no-data-dir");
    let cal_dir = tmp.path().join("cal");
    fs::create_dir_all(&cal_dir).expect("create cal dir");
    write_vtodo(&cal_dir, "b.ics", "uid-b", "Second item");
    write_vtodo(&cal_dir, "a.ics", "uid-a", "First item");

    let store = DirectoryCalDav::new(&cal_dir);
    let report = sync_caldav_items(&store, None, 1_700_000_000).expect("sync");

    assert_eq!(report.newly_seen, 2);
    assert_eq!(report.carried_seen, 0);
    assert_eq!(report.dropped_completed, 0);
    assert_eq!(report.items.len(), 2);
    assert_eq!(report.items[0].link, "caldav:uid-a");
    assert_eq!(report.items[1].link, "caldav:uid-b");
    assert_eq!(report.items[0].since, 1_700_000_000);
}

#[test]
fn sync_carries_first_seen_timestamp_and_orders_newest_first() {
    let tmp = TempDir::new("carry-since");
    let cal_dir = tmp.path().join("cal");
    let data_dir = tmp.path().join("data");
    fs::create_dir_all(&cal_dir).expect("create cal dir");
    fs::create_dir_all(&data_dir).expect("create data dir");

    write_vtodo(&cal_dir, "one.ics", "uid-1", "Original task");
    let store = DirectoryCalDav::new(&cal_dir);

    let first = sync_caldav_items(&store, Some(&data_dir), 1_000).expect("first sync");
    assert_eq!(first.newly_seen, 1);
    assert_eq!(first.carried_seen, 0);
    assert_eq!(first.dropped_completed, 0);
    assert_eq!(first.items[0].since, 1_000);

    write_vtodo(&cal_dir, "two.ics", "uid-2", "Newer task");
    let second = sync_caldav_items(&store, Some(&data_dir), 2_000).expect("second sync");
    assert_eq!(second.newly_seen, 1);
    assert_eq!(second.carried_seen, 1);
    assert_eq!(second.dropped_completed, 0);
    assert_eq!(second.items.len(), 2);
    assert_eq!(second.items[0].link, "caldav:uid-2");
    assert_eq!(second.items[0].since, 2_000);
    assert_eq!(second.items[1].link, "caldav:uid-1");
    assert_eq!(second.items[1].since, 1_000);

    let seen_path = data_dir.join("waiting/caldav_seen.json");
    assert!(seen_path.exists(), "caldav_seen.json should be persisted");
}

#[test]
fn sync_rejects_malicious_uid_from_backend() {
    let caldav = StaticCalDav {
        tasks: vec![("../bad".to_string(), "Injected".to_string())],
    };
    let err = sync_caldav_items(&caldav, None, 1_000).expect_err("must refuse traversal uid");
    assert!(matches!(err, CoreError::Refused(_)));
}

#[test]
fn complete_accepts_bare_and_prefixed_uid_and_drops_immediately() {
    let tmp = TempDir::new("complete-drop");
    let cal_dir = tmp.path().join("cal");
    let data_dir = tmp.path().join("data");
    fs::create_dir_all(&cal_dir).expect("create cal dir");
    fs::create_dir_all(&data_dir).expect("create data dir");

    write_vtodo(&cal_dir, "one.ics", "uid-1", "Task One");
    write_vtodo(&cal_dir, "two.ics", "uid-2", "Task Two");

    let store = DirectoryCalDav::new(&cal_dir).with_completed_utc("20261231T120000Z");
    let initial = sync_caldav_items(&store, Some(&data_dir), 1_000).expect("initial sync");
    assert_eq!(initial.items.len(), 2);

    let done_one = complete_caldav_waiting_item(&store, Some(&data_dir), "caldav:uid-1", 1_100)
        .expect("complete prefixed");
    assert_eq!(
        done_one,
        Source::CalDavTask {
            uid: "uid-1".to_string()
        }
    );

    let done_two = complete_caldav_waiting_item(&store, Some(&data_dir), "uid-2", 1_200)
        .expect("complete bare");
    assert_eq!(
        done_two,
        Source::CalDavTask {
            uid: "uid-2".to_string()
        }
    );

    let after = sync_caldav_items(&store, Some(&data_dir), 1_300).expect("after sync");
    assert!(after.items.is_empty());
    assert_eq!(after.dropped_completed, 0);

    let err = complete_caldav_waiting_item(&store, Some(&data_dir), "uid-1", 1_400)
        .expect_err("already completed");
    assert!(matches!(err, CoreError::Refused(_)));

    let one_ics = fs::read_to_string(cal_dir.join("one.ics")).expect("read one.ics");
    assert!(one_ics.contains("STATUS:COMPLETED"));
}

#[test]
fn load_waiting_with_caldav_merges_and_stores_zero_credentials() {
    let tmp = TempDir::new("merge-no-creds");
    let cal_dir = tmp.path().join("cal");
    let data_dir = tmp.path().join("data");
    fs::create_dir_all(&cal_dir).expect("create cal dir");
    fs::create_dir_all(&data_dir).expect("create data dir");

    write_vtodo(&cal_dir, "task.ics", "uid-merge", "Merged CalDAV item");
    let store = DirectoryCalDav::new(&cal_dir);

    let merged = load_waiting_with_caldav(&data_dir, &store, 5_000).expect("load merged");
    assert!(merged.iter().any(|item| item.link == "caldav:uid-merge"));

    let raw_seen =
        fs::read_to_string(data_dir.join("waiting/caldav_seen.json")).expect("read seen");
    for forbidden in ["password", "token", "secret", "Authorization", "Bearer"] {
        assert!(
            !raw_seen
                .to_ascii_lowercase()
                .contains(&forbidden.to_ascii_lowercase()),
            "seen file must not store credential field `{forbidden}`"
        );
    }
}

#[test]
fn carbon_refuses_dot_double_prefix_duplicate_uids_and_corrupt_seen_json() {
    for bad in [".", "caldav:.", "caldav:caldav:task-1"] {
        assert!(matches!(
            validate_caldav_uid(bad),
            Err(CoreError::Refused(_))
        ));
    }

    let dup_backend = StaticCalDav {
        tasks: vec![
            ("dup-1".to_string(), "First".to_string()),
            ("dup-1".to_string(), "Second".to_string()),
        ],
    };
    assert!(matches!(
        sync_caldav_items(&dup_backend, None, 1_000),
        Err(CoreError::Refused(_))
    ));

    let tmp = TempDir::new("corrupt-seen");
    let data_dir = tmp.path().join("data");
    fs::create_dir_all(data_dir.join("waiting")).unwrap();
    fs::write(data_dir.join("waiting/caldav_seen.json"), "{corrupt").unwrap();
    let ok_backend = StaticCalDav {
        tasks: vec![("uid-1".to_string(), "Task".to_string())],
    };
    assert!(matches!(
        sync_caldav_items(&ok_backend, Some(&data_dir), 1_000),
        Err(CoreError::Parse(_))
    ));
}
