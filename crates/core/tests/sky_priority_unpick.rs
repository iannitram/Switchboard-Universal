use std::path::{Path, PathBuf};
use switchboard_core::github::live::{self, pick, taken_off_line};
use switchboard_core::github::snapshot::SnapshotStore;
use switchboard_core::github::{Issue, RepoSnapshot};
use switchboard_core::sky::model::{self, PRIORITY_FILE};
use switchboard_core::sky::priority;
use switchboard_core::{backup_run, waiting, CoreError};

const NOW: i64 = 1_700_000_000;

fn temp_dir(tag: &str) -> PathBuf {
    let n = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let d = std::env::temp_dir().join(format!("sb-pu-{tag}-{}-{n}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn s(xs: &[&str]) -> Vec<String> {
    xs.iter().map(|x| (*x).to_string()).collect()
}

fn save_snap(data: &Path, repo: &str, issues: Vec<Issue>) {
    SnapshotStore::new(data)
        .save(&RepoSnapshot {
            repo: repo.into(),
            read_at: NOW - 60,
            issues,
            ..Default::default()
        })
        .unwrap();
}

#[test]
fn picked_list_filters_load_all_live_repos_backup_sky_and_waiting() {
    let data = temp_dir("filter");
    save_snap(&data, "a/one", vec![]);
    save_snap(
        &data,
        "b/two",
        vec![Issue {
            number: 7,
            title: "Needs decision".into(),
            state: "open".into(),
            labels: vec!["needs-ian".into()],
            ..Default::default()
        }],
    );
    let store = SnapshotStore::new(&data);
    let b_path = store.path_for("b/two");
    let b_bytes = std::fs::read(&b_path).unwrap();
    priority::write(&data, &s(&["a/one"]), NOW).unwrap();
    assert_eq!(
        store
            .load_all()
            .unwrap()
            .into_iter()
            .map(|x| x.repo)
            .collect::<Vec<_>>(),
        s(&["a/one"])
    );
    assert_eq!(live::repos(&data).unwrap(), s(&["a/one"]));
    assert_eq!(backup_run::repos(&data).unwrap(), s(&["a/one"]));
    assert_eq!(
        model::load(&data, NOW)
            .unwrap()
            .constellations
            .into_iter()
            .map(|c| c.repo)
            .collect::<Vec<_>>(),
        s(&["a/one"])
    );
    assert!(waiting::load_at(&data, NOW)
        .unwrap()
        .iter()
        .all(|i| !i.what.contains("b/two") && !i.link.contains("b/two")));
    assert_eq!(std::fs::read(&b_path).unwrap(), b_bytes);
    assert!(store.load("b/two").unwrap().is_some());
    std::fs::remove_dir_all(&data).unwrap();
}

#[test]
fn unreadable_snapshot_is_hidden_while_unpicked_and_shown_when_picked() {
    let data = temp_dir("unreadable");
    save_snap(&data, "a/one", vec![]);
    let store = SnapshotStore::new(&data);
    std::fs::write(store.path_for("b/two"), "{").unwrap();
    priority::write(&data, &s(&["a/one"]), NOW).unwrap();
    assert!(store.load_each().unwrap().1.is_empty());
    priority::write(&data, &s(&["a/one", "b/two"]), NOW).unwrap();
    let (_, bad) = store.load_each().unwrap();
    assert_eq!(bad.len(), 1);
    assert_eq!(bad[0].repo, "b/two");
    std::fs::remove_dir_all(&data).unwrap();
}

#[test]
fn unpicked_or_missing_priority_copy_loads_every_repo() {
    let data = temp_dir("all");
    save_snap(&data, "a/one", vec![]);
    save_snap(&data, "b/two", vec![]);
    let store = SnapshotStore::new(&data);
    assert_eq!(store.load_all().unwrap().len(), 2);
    std::fs::write(
        data.join(PRIORITY_FILE),
        r#"{"updated_at":"2023-11-14T22:13:20Z","order":["a/one"]}"#,
    )
    .unwrap();
    assert_eq!(store.load_all().unwrap().len(), 2);
    std::fs::remove_dir_all(&data).unwrap();
}

#[test]
fn empty_picked_list_loads_nothing_until_repos_are_picked_again() {
    let data = temp_dir("empty");
    save_snap(&data, "a/one", vec![]);
    save_snap(&data, "b/two", vec![]);
    priority::write(&data, &[], NOW).unwrap();
    assert!(SnapshotStore::new(&data).load_all().unwrap().is_empty());
    assert!(live::repos(&data).unwrap().is_empty());
    priority::write(&data, &s(&["a/one", "b/two"]), NOW).unwrap();
    assert_eq!(SnapshotStore::new(&data).load_all().unwrap().len(), 2);
    assert_eq!(live::repos(&data).unwrap(), s(&["a/one", "b/two"]));
    std::fs::remove_dir_all(&data).unwrap();
}

#[test]
fn pick_returns_removed_repos_handles_refusals_and_bad_priority_file() {
    let data = temp_dir("pick");
    save_snap(&data, "a/one", vec![]);
    save_snap(&data, "b/two", vec![]);
    assert_eq!(pick(&data, &s(&["a/one"]), NOW).unwrap(), s(&["b/two"]));
    let saved = priority::read(&data).unwrap().unwrap();
    assert_eq!((saved.order, saved.picked), (s(&["a/one"]), true));
    assert!(pick(&data, &s(&["a/one"]), NOW).unwrap().is_empty());
    assert_eq!(pick(&data, &s(&["b/two"]), NOW).unwrap(), s(&["a/one"]));
    let before = std::fs::read(data.join(PRIORITY_FILE)).unwrap();
    assert!(
        matches!(pick(&data, &s(&["a"]), NOW), Err(CoreError::Refused(m)) if m.contains("not owner/name"))
    );
    assert_eq!(std::fs::read(data.join(PRIORITY_FILE)).unwrap(), before);
    std::fs::write(data.join(PRIORITY_FILE), "{").unwrap();
    assert!(pick(&data, &s(&["a/one"]), NOW).unwrap().is_empty());
    assert_eq!(priority::read(&data).unwrap().unwrap().order, s(&["a/one"]));
    std::fs::remove_dir_all(&data).unwrap();
}

#[test]
fn taken_off_line_formats_expected_text() {
    assert_eq!(taken_off_line(&[]), None);
    assert_eq!(
        taken_off_line(&s(&["b/two", "c/three"])),
        Some("Taken off the list: b/two, c/three. A repo off the list is no longer read, shown or backed up weekly; its stored data and its backups stay on disk.".into())
    );
}
