//! WAIT-1 (#584): an IT ticket's source names its repo, so two repos' tickets with one number
//! are two items, and an item first seen before the repo was recorded keeps its first-seen time.

use std::path::{Path, PathBuf};

use serde_json::json;
use switchboard_core::github::snapshot::SnapshotStore;
use switchboard_core::github::{Issue, RepoSnapshot};
use switchboard_core::waiting::{
    carry, carry_seen, from_snapshots, record_seen, Item, LocalItems, Source,
};

const T0: i64 = 1_800_000_000;
const T1: i64 = 1_800_000_900;

fn data_dir(tag: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let d = std::env::temp_dir().join(format!("sb-584-{tag}-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn it_issue(number: u64) -> Issue {
    Issue {
        number,
        title: format!("Ticket {number}"),
        state: "open".to_string(),
        labels: vec!["it".to_string(), "needs-ian".to_string()],
        ..Issue::default()
    }
}

fn snap(repo: &str, read_at: i64, numbers: &[u64]) -> RepoSnapshot {
    RepoSnapshot {
        repo: repo.to_string(),
        read_at,
        issues: numbers.iter().map(|n| it_issue(*n)).collect(),
        ..RepoSnapshot::default()
    }
}

/// The seen file as an earlier build wrote it: an IT ticket's source has no repo.
fn write_old_seen(data: &Path, since: i64) {
    let old = json!([{
        "what": "o/r#8: Ticket 8",
        "why": "An IT ticket labelled needs-ian.",
        "source": { "ItTicket": { "number": 8 } },
        "link": "https://github.com/o/r/issues/8",
        "action": "Open ticket",
        "since": since
    }]);
    std::fs::create_dir_all(data.join("waiting")).unwrap();
    std::fs::write(data.join("waiting").join("seen.json"), old.to_string()).unwrap();
}

fn seen_file_items(data: &Path) -> Vec<Item> {
    let text = std::fs::read_to_string(data.join("waiting").join("seen.json")).unwrap();
    serde_json::from_str(&text).unwrap()
}

#[test]
fn an_it_ticket_source_names_its_repo() {
    let items = from_snapshots(&[snap("owner/pipeline", T0, &[1])]);
    assert_eq!(
        items[0].source,
        Source::ItTicket {
            repo: "owner/pipeline".to_string(),
            number: 1
        }
    );
    assert_eq!(items[0].link, "https://github.com/owner/pipeline/issues/1");
}

#[test]
fn an_old_it_ticket_source_without_a_repo_still_loads_with_an_empty_one() {
    let source: Source = serde_json::from_str(r#"{"ItTicket":{"number":8}}"#).unwrap();
    assert_eq!(
        source,
        Source::ItTicket {
            repo: String::new(),
            number: 8
        }
    );
}

#[test]
fn an_it_ticket_source_serializes_with_both_keys() {
    let source = Source::ItTicket {
        repo: "o/r".to_string(),
        number: 8,
    };
    let value = serde_json::to_value(&source).unwrap();
    assert_eq!(value, json!({ "ItTicket": { "repo": "o/r", "number": 8 } }));
}

#[test]
fn carry_gives_an_old_it_ticket_its_first_seen_time() {
    let old = vec![Item {
        what: "o/r#8: Ticket 8".to_string(),
        why: "An IT ticket labelled needs-ian.".to_string(),
        source: Source::ItTicket {
            repo: String::new(),
            number: 8,
        },
        link: "https://github.com/o/r/issues/8".to_string(),
        action: "Open ticket".to_string(),
        since: T0,
    }];
    let next = from_snapshots(&[snap("o/r", T1, &[8])]);
    let carried = carry(&old, next);
    assert_eq!(carried[0].since, T0);
    assert_eq!(
        carried[0].source,
        Source::ItTicket {
            repo: "o/r".to_string(),
            number: 8
        }
    );
}

#[test]
fn carry_seen_and_record_seen_keep_the_time_of_an_old_seen_file() {
    let data = data_dir("old-seen");
    write_old_seen(&data, T0);
    SnapshotStore::new(&data)
        .save(&snap("o/r", T1, &[8]))
        .unwrap();

    let items = from_snapshots(&[snap("o/r", T1, &[8])]);
    let carried = carry_seen(&data, items);
    assert_eq!(carried[0].since, T0);

    record_seen(&data).unwrap();
    let stored = seen_file_items(&data);
    assert_eq!(stored.len(), 1);
    assert_eq!(
        stored[0].source,
        Source::ItTicket {
            repo: "o/r".to_string(),
            number: 8
        }
    );
    assert_eq!(stored[0].since, T0);
    std::fs::remove_dir_all(&data).ok();
}

#[test]
fn two_repos_tickets_with_one_number_keep_two_times() {
    let a = from_snapshots(&[snap("owner/alpha", T0, &[5])]);
    let b = from_snapshots(&[snap("owner/beta", T1, &[5])]);
    assert_ne!(a[0].link, b[0].link);

    // The read that first saw alpha's ticket at T0 gives beta's at T1: beta keeps T1.
    let carried = carry(&a, b);
    assert_eq!(carried[0].since, T1);
}

/// One old entry with no repo and two repos that hold its number: the link the old entry was
/// stored with names its repo, so that repo's ticket alone takes the old time.
#[test]
fn an_old_entry_with_no_repo_gives_its_time_only_to_the_ticket_its_link_names() {
    let old = vec![Item {
        source: Source::ItTicket {
            repo: String::new(),
            number: 5,
        },
        since: T0,
        ..from_snapshots(&[snap("owner/beta", T0, &[5])]).remove(0)
    }];
    let next = from_snapshots(&[snap("owner/alpha", T1, &[5]), snap("owner/beta", T1, &[5])]);
    let carried = carry(&old, next);
    let times: Vec<(&str, i64)> = carried.iter().map(|i| (i.link.as_str(), i.since)).collect();
    assert_eq!(
        times,
        [
            ("https://github.com/owner/alpha/issues/5", T1),
            ("https://github.com/owner/beta/issues/5", T0),
        ]
    );
}

/// An entry that carries a repo is matched by that repo and number only: a ticket whose number
/// differs keeps its own time, old shape or new.
#[test]
fn another_number_never_takes_an_old_time() {
    let mut old = from_snapshots(&[snap("o/r", T0, &[8])]);
    let mut bare = old[0].clone();
    bare.source = Source::ItTicket {
        repo: String::new(),
        number: 9,
    };
    old.push(bare);
    // The same link as the stored entries, another number in the source.
    let mut next = from_snapshots(&[snap("o/r", T1, &[7])]);
    next[0].link = old[0].link.clone();
    assert_eq!(carry(&old, next)[0].since, T1);
}

/// `local.json` never holds an IT ticket item; one found there in the old shape still reads,
/// with an empty repo, and the file is left as it is.
#[test]
fn an_old_it_ticket_in_the_local_items_file_still_reads() {
    let data = data_dir("old-local");
    write_old_seen(&data, T0);
    let seen = data.join("waiting").join("seen.json");
    let local = LocalItems::new(&data);
    std::fs::rename(&seen, local.path()).unwrap();
    let before = std::fs::read_to_string(local.path()).unwrap();

    let items = local.load().unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(
        items[0].source,
        Source::ItTicket {
            repo: String::new(),
            number: 8
        }
    );
    assert_eq!(items[0].since, T0);
    assert_eq!(std::fs::read_to_string(local.path()).unwrap(), before);
    std::fs::remove_dir_all(&data).ok();
}

/// `record_seen` over an old file whose ticket is still open writes the repo once; a second
/// record finds nothing to change.
#[test]
fn a_second_record_leaves_the_rewritten_file_as_it_is() {
    let data = data_dir("twice");
    write_old_seen(&data, T0);
    SnapshotStore::new(&data)
        .save(&snap("o/r", T1, &[8]))
        .unwrap();
    record_seen(&data).unwrap();
    let seen = data.join("waiting").join("seen.json");
    let once = std::fs::read_to_string(&seen).unwrap();
    assert!(once.contains("\"repo\""), "{once}");
    record_seen(&data).unwrap();
    assert_eq!(std::fs::read_to_string(&seen).unwrap(), once);
    assert_eq!(seen_file_items(&data)[0].since, T0);
    std::fs::remove_dir_all(&data).ok();
}
