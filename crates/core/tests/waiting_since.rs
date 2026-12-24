//! Tests for WAIT-1 `since` (an item keeps the time it first showed): the poll's reads move the
//! snapshot's `read_at`, but a labelled item's `since` stays the read that first saw it, through
//! `live::tick` and `waiting::load_at` over one app data folder.

use std::path::{Path, PathBuf};

use serde_json::{json, Value};
use switchboard_core::clock::FixedClock;
use switchboard_core::github::live::tick;
use switchboard_core::github::transport::{Recorded, RestAnswer};
use switchboard_core::waiting::{load_at, Item};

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
