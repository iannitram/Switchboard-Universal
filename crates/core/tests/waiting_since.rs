//! Tests for WAIT-1 `since` (an item keeps the time it first showed): the poll's reads move the
//! snapshot's `read_at`, but a labelled item's `since` stays the read that first saw it, through
//! `live::tick` and `waiting::load_at` over one app data folder.

use std::path::{Path, PathBuf};

use serde_json::{json, Value};
use switchboard_core::clock::FixedClock;
use switchboard_core::github::live::{after_write, refresh_all, tick};
use switchboard_core::github::snapshot::SnapshotStore;
use switchboard_core::github::transport::{Recorded, RestAnswer};
use switchboard_core::github::{Issue, RepoSnapshot};
use switchboard_core::read;
use switchboard_core::waiting::{load_at, record_seen, Item, Source};

const T0: i64 = 1_800_000_000;
const REPO: &str = "owner/repo";

fn data_dir(tag: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let d = std::env::temp_dir().join(format!("sb-since-{tag}-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    // The poll reads the repos the priority copy names (GH-1), so the copy names REPO.
    let copy = json!({ "updated_at": "2026-12-23T12:00:00Z", "order": [REPO] });
    std::fs::write(d.join("priority.json"), copy.to_string()).unwrap();
    d
}

/// One GraphQL answer: one open issue #7, with `labels` on it.
fn answer(labels: &[&str]) -> Value {
    let label_nodes: Vec<Value> = labels.iter().map(|name| json!({ "name": name })).collect();
    json!({
        "repository": {
            "isArchived": false,
            "labels": { "nodes": [] },
            "milestones": { "nodes": [] },
            "issues": {
                "pageInfo": { "hasNextPage": false, "endCursor": null },
                "nodes": [{
                    "number": 7,
                    "title": "Waiting for me",
                    "state": "OPEN",
                    "body": "",
                    "labels": { "nodes": label_nodes },
                    "milestone": null,
                    "timelineItems": { "nodes": [] }
                }]
            },
            "pullRequests": { "nodes": [] },
            "roadmap": null,
            "codeMap": null
        }
    })
}

fn changed(etag: &str) -> RestAnswer {
    RestAnswer {
        status: 200,
        etag: Some(etag.to_string()),
        body: json!([]),
    }
}

fn unchanged_304(etag: &str) -> RestAnswer {
    RestAnswer {
        status: 304,
        etag: Some(etag.to_string()),
        body: Value::Null,
    }
}

/// The one item of `REPO`'s issue #7 at `load_at`, `None` when no item shows.
fn issue_item(data: &Path, now: i64) -> Option<Item> {
    load_at(data, now)
        .unwrap()
        .into_iter()
        .find(|item| item.what.starts_with("owner/repo#7"))
}

#[test]
fn a_later_read_of_the_same_label_keeps_the_first_since() {
    let data = data_dir("keep");
    let clock = FixedClock::at(T0);
    let t = Recorded::new(
        vec![answer(&["needs-ian"]), answer(&["needs-ian"])],
        vec![changed("\"e1\""), changed("\"e2\"")],
    );
    tick(&t, &data, &clock).unwrap();
    assert_eq!(issue_item(&data, T0).unwrap().since, T0);

    clock.advance(600);
    tick(&t, &data, &clock).unwrap();
    assert_eq!(issue_item(&data, T0 + 600).unwrap().since, T0);
}

#[test]
fn a_304_answer_does_not_move_the_since() {
    let data = data_dir("304");
    let clock = FixedClock::at(T0);
    // The first read has no stored ETag, so it asks GraphQL only; the second asks REST first.
    let t = Recorded::new(vec![answer(&["needs-ian"])], vec![]);
    tick(&t, &data, &clock).unwrap();

    t.rest.lock().unwrap().push(unchanged_304("\"e1\""));
    clock.advance(600);
    tick(&t, &data, &clock).unwrap();
    assert_eq!(issue_item(&data, T0 + 600).unwrap().since, T0);
}

#[test]
fn a_removed_label_drops_the_item_and_a_new_label_takes_the_new_read_time() {
    let data = data_dir("relabel");
    let clock = FixedClock::at(T0);
    let t = Recorded::new(
        vec![answer(&["needs-ian"]), answer(&[]), answer(&["needs-ian"])],
        vec![changed("\"e1\""), changed("\"e2\""), changed("\"e3\"")],
    );
    tick(&t, &data, &clock).unwrap();
    assert!(issue_item(&data, T0).is_some());

    clock.advance(600);
    tick(&t, &data, &clock).unwrap();
    assert!(issue_item(&data, T0 + 600).is_none());

    clock.advance(600);
    tick(&t, &data, &clock).unwrap();
    assert_eq!(issue_item(&data, T0 + 1_200).unwrap().since, T0 + 1_200);
}

#[test]
fn with_no_seen_file_the_items_are_as_the_snapshot_gives_them() {
    let data = data_dir("noseen");
    let clock = FixedClock::at(T0);
    let t = Recorded::new(vec![answer(&["needs-ian"])], vec![changed("\"e1\"")]);
    tick(&t, &data, &clock).unwrap();
    std::fs::remove_file(data.join("waiting").join("seen.json")).ok();
    assert_eq!(issue_item(&data, T0 + 300).unwrap().since, T0);
}

/// `<data>/waiting/seen.json`.
fn seen_path(data: &Path) -> PathBuf {
    data.join("waiting").join("seen.json")
}

/// The items `seen.json` holds.
fn seen(data: &Path) -> Vec<Item> {
    serde_json::from_str(&std::fs::read_to_string(seen_path(data)).unwrap()).unwrap()
}

/// Store a snapshot of `repo` read at `read_at`, its open issue #7 labelled as needing me.
fn store(data: &Path, repo: &str, read_at: i64) {
    let snap = RepoSnapshot {
        repo: repo.to_string(),
        read_at,
        issues: vec![Issue {
            number: 7,
            title: "Waiting for me".to_string(),
            state: "open".to_string(),
            labels: vec!["needs-ian".to_string()],
            ..Issue::default()
        }],
        ..RepoSnapshot::default()
    };
    SnapshotStore::new(data).save(&snap).unwrap();
}

#[test]
fn the_faces_read_model_gives_the_same_since() {
    let data = data_dir("faces");
    store(&data, REPO, T0);
    record_seen(&data).unwrap();
    store(&data, REPO, T0 + 600);
    record_seen(&data).unwrap();
    let answer = read::waiting::load(&data, T0 + 600).unwrap();
    let item = answer
        .items
        .iter()
        .find(|item| item.what.starts_with("owner/repo#7"))
        .unwrap();
    assert_eq!(item.since, T0);
}

#[test]
fn the_same_number_in_two_repos_keeps_two_times() {
    let data = data_dir("repos");
    store(&data, "owner/one", T0);
    record_seen(&data).unwrap();
    store(&data, "owner/two", T0 + 600);
    record_seen(&data).unwrap();
    let times: Vec<(Source, i64)> = seen(&data)
        .into_iter()
        .map(|item| (item.source, item.since))
        .collect();
    let needs_me = |repo: &str| Source::NeedsMe {
        repo: repo.to_string(),
        number: 7,
    };
    assert_eq!(
        times,
        [
            (needs_me("owner/one"), T0),
            (needs_me("owner/two"), T0 + 600)
        ]
    );
}

#[test]
fn an_item_that_goes_away_leaves_the_file() {
    let data = data_dir("prune");
    let clock = FixedClock::at(T0);
    let t = Recorded::new(
        vec![answer(&["needs-ian"]), answer(&[])],
        vec![changed("\"e1\""), changed("\"e2\"")],
    );
    tick(&t, &data, &clock).unwrap();
    assert_eq!(seen(&data).len(), 1);
    clock.advance(600);
    tick(&t, &data, &clock).unwrap();
    assert!(seen(&data).is_empty());
}

#[test]
fn a_file_that_does_not_parse_is_written_anew() {
    let data = data_dir("bad");
    store(&data, REPO, T0);
    std::fs::create_dir_all(data.join("waiting")).unwrap();
    std::fs::write(seen_path(&data), "[{").unwrap();
    // A read changes nothing over it, and writes nothing.
    assert_eq!(issue_item(&data, T0).unwrap().since, T0);
    assert_eq!(std::fs::read_to_string(seen_path(&data)).unwrap(), "[{");

    record_seen(&data).unwrap();
    store(&data, REPO, T0 + 600);
    record_seen(&data).unwrap();
    assert_eq!(issue_item(&data, T0 + 600).unwrap().since, T0);
}

#[test]
fn a_record_that_fails_does_not_fail_the_read() {
    let data = data_dir("fails");
    std::fs::create_dir_all(seen_path(&data)).unwrap();
    assert!(record_seen(&data).is_err());
    let t = Recorded::new(vec![answer(&["needs-ian"])], vec![]);
    assert_eq!(tick(&t, &data, &FixedClock::at(T0)).unwrap(), [REPO]);
    assert_eq!(issue_item(&data, T0).unwrap().since, T0);
}

#[test]
fn a_refresh_and_a_read_after_a_write_record_too() {
    let data = data_dir("refresh");
    let clock = FixedClock::at(T0);
    let t = Recorded::new(vec![answer(&["needs-ian"]), answer(&["needs-ian"])], vec![]);
    refresh_all(&t, &data, &clock).unwrap();
    assert_eq!(seen(&data)[0].since, T0);

    std::fs::remove_file(seen_path(&data)).unwrap();
    clock.advance(600);
    after_write(&t, &data, &clock, REPO).unwrap();
    assert_eq!(seen(&data)[0].since, T0 + 600);
}
