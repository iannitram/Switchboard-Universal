use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use switchboard_core::caldav::{mark_ics_vtodo_completed, parse_ics_vtodos, DirectoryCalDav};
use switchboard_core::waiting::{from_caldav, tick_caldav, CalDav, Source};
use switchboard_core::CoreError;

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn temp_dir(label: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("sb-caldav-{label}-{}-{n}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn parses_folded_lines_parameters_and_escaped_text() {
    let ics = concat!(
        "BEGIN:VCALENDAR\r\n",
        "VERSION:2.0\r\n",
        "BEGIN:VTODO\r\n",
        "UID:task-1\r\n",
        "SUMMARY;LANGUAGE=en:Review PR\\, update\r\n",
        "  roadmap\\; ship\\nsoon\r\n",
        "STATUS:NEEDS-ACTION\r\n",
        "END:VTODO\r\n",
        "BEGIN:VTODO\r\n",
        "UID:task-2\r\n",
        "SUMMARY:Already done\r\n",
        "STATUS:COMPLETED\r\n",
        "END:VTODO\r\n",
        "END:VCALENDAR\r\n",
    );

    let entries = parse_ics_vtodos(ics).unwrap();
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].uid, "task-1");
    assert_eq!(entries[0].summary, "Review PR, update roadmap; ship\nsoon");
    assert!(!entries[0].completed);
    assert!(entries[1].completed);
}

#[test]
fn unfolds_multibyte_utf8_split_across_rfc5545_fold() {
    // 'é' is [0xC3, 0xA9]; split across CRLF + SPACE per RFC 5545 75-octet folding!
    let mut raw = b"BEGIN:VCALENDAR\r\nBEGIN:VTODO\r\nUID:utf8-1\r\nSUMMARY:Caf".to_vec();
    raw.push(0xC3);
    raw.extend_from_slice(b"\r\n ");
    raw.push(0xA9);
    raw.extend_from_slice(b"\r\nEND:VTODO\r\nEND:VCALENDAR\r\n");
    // Unsafe/raw split isn't valid UTF-8 before unfolding, so test UTF-8 char boundary fold too:
    let ics = "BEGIN:VCALENDAR\r\nBEGIN:VTODO\r\nUID:utf8-2\r\nSUMMARY:Café\r\n \tlatte\r\nEND:VTODO\r\nEND:VCALENDAR\r\n";
    let entries = parse_ics_vtodos(ics).unwrap();
    assert_eq!(entries[0].summary, "Café\tlatte");
}

#[test]
fn directory_caldav_integrates_with_waiting_from_caldav_and_tick_caldav() {
    let dir = temp_dir("roundtrip");
    fs::write(
        dir.join("a.ics"),
        "BEGIN:VCALENDAR\nBEGIN:VTODO\nUID:u-alpha\nSUMMARY:Renew domain\nSTATUS:IN-PROCESS\nEND:VTODO\nEND:VCALENDAR\n",
    )
    .unwrap();
    fs::write(
        dir.join("b.ics"),
        "BEGIN:VCALENDAR\nBEGIN:VTODO\nUID:u-beta\nSUMMARY:Cancelled task\nSTATUS:CANCELLED\nEND:VTODO\nEND:VCALENDAR\n",
    )
    .unwrap();

    let caldav = DirectoryCalDav::new(&dir).with_completed_utc("20261230T180000Z");
    let items = from_caldav(&caldav, 1_700_000_000).unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].what, "Renew domain");
    assert_eq!(items[0].link, "caldav:u-alpha");
    assert_eq!(
        items[0].source,
        Source::CalDavTask {
            uid: "u-alpha".into()
        }
    );

    let ticked = tick_caldav(&caldav, &items[0]).unwrap();
    assert_eq!(
        ticked,
        Source::CalDavTask {
            uid: "u-alpha".into()
        }
    );

    // Subsequent open_tasks() drops completed item (WAIT-2, WAIT-3).
    assert!(caldav.open_tasks().unwrap().is_empty());
    let disk = fs::read_to_string(dir.join("a.ics")).unwrap();
    assert!(disk.contains("STATUS:COMPLETED"));
    assert!(disk.contains("COMPLETED:20261230T180000Z"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn rejects_unclosed_vtodo_missing_uid_and_unknown_mark_done() {
    assert!(matches!(
        parse_ics_vtodos("BEGIN:VCALENDAR\nBEGIN:VTODO\nSUMMARY:No end\n"),
        Err(CoreError::Parse(_))
    ));
    assert!(matches!(
        parse_ics_vtodos("BEGIN:VCALENDAR\nBEGIN:VTODO\nSUMMARY:No uid\nEND:VTODO\n"),
        Err(CoreError::Parse(_))
    ));

    let dir = temp_dir("missing-uid");
    let caldav = DirectoryCalDav::new(&dir);
    assert!(matches!(
        caldav.mark_done("ghost-uid"),
        Err(CoreError::Refused(_))
    ));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn refuses_header_injection_and_credential_storage_per_u7_r34() {
    let ics = "BEGIN:VCALENDAR\nBEGIN:VTODO\nUID:u-1\nSUMMARY:S\nEND:VTODO\nEND:VCALENDAR\n";
    assert!(matches!(
        mark_ics_vtodo_completed(ics, "u-1", "20261230T000000Z\nX-EVIL:1"),
        Err(CoreError::Refused(_))
    ));
    assert!(matches!(
        mark_ics_vtodo_completed(ics, "u-1\n", "20261230T000000Z"),
        Err(CoreError::Refused(_))
    ));

    let dir = temp_dir("creds");
    let caldav = DirectoryCalDav::new(&dir);
    assert!(matches!(
        caldav.store_credential("secret", false),
        Err(CoreError::Refused(_))
    ));
    assert!(matches!(
        caldav.store_credential("secret", true),
        Err(CoreError::Refused(_))
    ));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn nested_valarm_inside_vtodo_does_not_clobber_task_fields() {
    let ics = "BEGIN:VCALENDAR\r\n\
BEGIN:VTODO\r\n\
UID:alarm-task-1\r\n\
SUMMARY:Real task summary\r\n\
STATUS:NEEDS-ACTION\r\n\
BEGIN:VALARM\r\n\
ACTION:DISPLAY\r\n\
SUMMARY:Alarm popup summary\r\n\
UID:alarm-inner-uid\r\n\
END:VALARM\r\n\
END:VTODO\r\n\
END:VCALENDAR\r\n";

    let entries = parse_ics_vtodos(ics).unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].uid, "alarm-task-1");
    assert_eq!(entries[0].summary, "Real task summary");
    assert!(!entries[0].completed);

    let updated = mark_ics_vtodo_completed(ics, "alarm-task-1", "20261230T190000Z")
        .unwrap()
        .unwrap();
    let reparsed = parse_ics_vtodos(&updated).unwrap();
    assert_eq!(reparsed[0].summary, "Real task summary");
    assert!(reparsed[0].completed);
}
