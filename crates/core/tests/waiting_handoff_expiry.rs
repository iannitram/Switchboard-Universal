//! WAIT-1: a Claude handoff left unopened for 7 days leaves the Waiting on you list.

use std::path::{Path, PathBuf};

use switchboard_core::read::waiting::load;
use switchboard_core::rules::GuardedAction;
use switchboard_core::waiting::{
    add_handoff, guarded_item, handoff_expired, handoff_item, handoff_key, load_at, open_handoff,
    Item, LocalItems, Source, HANDOFF_EXPIRY_DAYS,
};

const T: i64 = 1_794_121_200;
const DAY: i64 = 86_400;

fn data_dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sb-expiry-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn delete_request(at: i64) -> Item {
    let action = GuardedAction::DeleteRepo {
        repo: "owner/old".to_string(),
    };
    guarded_item(&action, "Delete owner/old: confirm in the app", at)
}

fn links(items: &[Item]) -> Vec<&str> {
    items
        .iter()
        .filter(|i| matches!(i.source, Source::Handoff { .. }))
        .map(|i| i.link.as_str())
        .collect()
}

fn files(data: &Path) -> (String, String) {
    let read = |name: &str| std::fs::read_to_string(data.join("waiting").join(name)).unwrap();
    (read("local.json"), read("handoffs.json"))
}

#[test]
fn a_handoff_expires_at_seven_days_and_no_other_source_does() {
    assert_eq!(HANDOFF_EXPIRY_DAYS, 7);
    let item = handoff_item("h-1", T);
    assert!(!handoff_expired(&item, T));
    assert!(!handoff_expired(&item, T + 7 * DAY - 1));
    assert!(handoff_expired(&item, T + 7 * DAY));
    let guarded = delete_request(T);
    assert!(!handoff_expired(&guarded, T + 7 * DAY));
    assert!(!handoff_expired(&guarded, T + 3650 * DAY));
}

#[test]
fn both_reads_leave_an_expired_handoff_out_and_write_nothing() {
    let data = data_dir("reads");
    add_handoff(&data, "first ask", T).unwrap();
    let link = format!("handoff:{}", handoff_key("first ask"));
    let before = files(&data);

    let at = T + 6 * DAY;
    assert_eq!(links(&load_at(&data, at).unwrap()), [link.as_str()]);
    let answer = load(&data, at).unwrap();
    assert_eq!(links(&answer.items), [link.as_str()]);
    assert!(!answer.nothing_read);

    let at = T + 7 * DAY;
    assert!(links(&load_at(&data, at).unwrap()).is_empty());
    let answer = load(&data, at).unwrap();
    assert!(links(&answer.items).is_empty());
    assert!(answer.nothing_read);

    assert_eq!(files(&data), before);
    // The prompt is still kept, so the handoff still opens by its id.
    assert_eq!(
        open_handoff(&data, &handoff_key("first ask"))
            .unwrap()
            .as_deref(),
        Some("first ask")
    );
}

#[test]
fn the_next_handoff_kept_clears_the_expired_ones() {
    let data = data_dir("clear");
    add_handoff(&data, "first ask", T).unwrap();
    add_handoff(&data, "second ask", T + 8 * DAY).unwrap();

    let items = LocalItems::new(&data).load().unwrap();
    let second = handoff_key("second ask");
    assert_eq!(links(&items), [format!("handoff:{second}")]);
    assert_eq!(items.len(), 1);
    let (_, prompts) = files(&data);
    let prompts: std::collections::BTreeMap<String, String> =
        serde_json::from_str(&prompts).unwrap();
    assert_eq!(
        prompts.into_iter().collect::<Vec<_>>(),
        [(second, "second ask".to_string())]
    );
}

/// The same ask again after it expired is a new handoff, shown from the new time.
#[test]
fn an_expired_handoff_asked_again_is_listed_again() {
    let data = data_dir("again");
    add_handoff(&data, "first ask", T).unwrap();
    add_handoff(&data, "first ask", T + 8 * DAY).unwrap();

    let items = load_at(&data, T + 8 * DAY).unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].since, T + 8 * DAY);
    assert_eq!(
        open_handoff(&data, &handoff_key("first ask"))
            .unwrap()
            .as_deref(),
        Some("first ask")
    );
}

#[test]
fn an_old_guarded_request_is_still_listed_and_kept() {
    let data = data_dir("guarded");
    let item = delete_request(T);
    LocalItems::new(&data).add(item.clone()).unwrap();
    add_handoff(&data, "an ask", T + 30 * DAY).unwrap();

    let at = T + 30 * DAY;
    assert!(load_at(&data, at).unwrap().contains(&item));
    assert!(load(&data, at).unwrap().items.contains(&item));
    assert!(LocalItems::new(&data).load().unwrap().contains(&item));
}
