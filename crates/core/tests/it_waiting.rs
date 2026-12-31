use std::path::{Path, PathBuf};

use switchboard_core::it_waiting::{
    classify_escalations, is_it_triage_waiting_item, sync_it_triage_waiting, triage_waiting_link,
    EscalationReason, TriageCandidateTicket, DEFAULT_MAX_TRIAGE_ATTEMPTS,
};
use switchboard_core::lock::run_tag;
use switchboard_core::waiting::{Item, LocalItems, Source};
use switchboard_core::CoreError;

struct TempDir(PathBuf);

impl TempDir {
    fn new(prefix: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("sb-{prefix}-{}", run_tag()));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        Self(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn ticket(
    sig: &str,
    repo: &str,
    issue: Option<u64>,
    title: &str,
    origin: &str,
    failed_attempts: u32,
) -> TriageCandidateTicket {
    TriageCandidateTicket {
        signature_key: sig.to_string(),
        repo: repo.to_string(),
        issue_number: issue,
        title: title.to_string(),
        origin_machine: origin.to_string(),
        failed_attempts,
    }
}

#[test]
fn unroutable_single_machine_fleet_escalates() {
    let tickets = vec![ticket(
        "it-git-001",
        "org/alpha",
        Some(11),
        "IT: git push failed",
        "machine-a",
        0,
    )];
    let available = vec!["machine-a".to_string()];

    let escalated = classify_escalations(&tickets, &available, DEFAULT_MAX_TRIAGE_ATTEMPTS)
        .expect("classify ok");
    assert_eq!(escalated.len(), 1);
    assert_eq!(
        escalated[0].reason,
        EscalationReason::UnroutableNoEligibleMachine
    );
}

#[test]
fn max_attempts_exhaustion_escalates_even_when_peer_exists() {
    let tickets = vec![
        ticket(
            "it-cargo-001",
            "org/alpha",
            Some(21),
            "IT: cargo check failed",
            "machine-a",
            1,
        ),
        ticket(
            "it-cargo-002",
            "org/alpha",
            Some(22),
            "IT: cargo test failed",
            "machine-a",
            2,
        ),
    ];
    let available = vec!["machine-a".to_string(), "worker-b".to_string()];

    let escalated = classify_escalations(&tickets, &available, DEFAULT_MAX_TRIAGE_ATTEMPTS)
        .expect("classify ok");
    assert_eq!(escalated.len(), 1);
    assert_eq!(escalated[0].ticket.signature_key, "it-cargo-002");
    assert_eq!(
        escalated[0].reason,
        EscalationReason::MaxTriageAttemptsReached
    );
}

#[test]
fn since_timestamp_is_preserved_across_repeated_sync_ticks() {
    let temp = TempDir::new("it-wait-since");
    let tickets = vec![ticket(
        "it-net-100",
        "org/alpha",
        Some(100),
        "IT: network reset",
        "machine-a",
        2,
    )];
    let available = vec!["machine-a".to_string(), "worker-b".to_string()];

    let first = sync_it_triage_waiting(
        temp.path(),
        &tickets,
        &available,
        DEFAULT_MAX_TRIAGE_ATTEMPTS,
        1_000,
    )
    .expect("first sync");
    assert_eq!(first.added, 1);
    assert_eq!(first.kept, 0);
    assert_eq!(first.removed, 0);

    let second = sync_it_triage_waiting(
        temp.path(),
        &tickets,
        &available,
        DEFAULT_MAX_TRIAGE_ATTEMPTS,
        9_999,
    )
    .expect("second sync");
    assert_eq!(second.added, 0);
    assert_eq!(second.kept, 1);
    assert_eq!(second.removed, 0);

    let items = LocalItems::new(temp.path()).load().expect("load local");
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].since, 1_000);
    assert_eq!(items[0].link, triage_waiting_link("it-net-100"));
    assert!(is_it_triage_waiting_item(&items[0]));
}

#[test]
fn resolution_cleanup_removes_only_triage_items_and_keeps_unrelated() {
    let temp = TempDir::new("it-wait-cleanup");
    let local = LocalItems::new(temp.path());
    let unrelated = Item {
        what: "Confirm archive org/alpha".to_string(),
        why: "Guarded action".to_string(),
        source: Source::GuardedAction {
            text: "archive org/alpha".to_string(),
        },
        link: "https://github.com/org/alpha".to_string(),
        action: "Confirm in the app".to_string(),
        since: 500,
    };
    local.add(unrelated.clone()).expect("add unrelated");

    let tickets = vec![ticket(
        "it-disk-9",
        "org/alpha",
        None,
        "IT: disk full",
        "machine-a",
        0,
    )];
    sync_it_triage_waiting(
        temp.path(),
        &tickets,
        &["machine-a".to_string()],
        DEFAULT_MAX_TRIAGE_ATTEMPTS,
        1_200,
    )
    .expect("escalate");
    assert_eq!(local.load().unwrap().len(), 2);

    // Resolve by adding peer machine and resetting attempts.
    let resolved = sync_it_triage_waiting(
        temp.path(),
        &[],
        &["machine-a".to_string(), "worker-b".to_string()],
        DEFAULT_MAX_TRIAGE_ATTEMPTS,
        2_000,
    )
    .expect("resolve sync");
    assert_eq!(resolved.removed, 1);
    assert_eq!(local.load().unwrap(), vec![unrelated]);
}

#[test]
fn multiple_unissued_signatures_coexist_without_colliding() {
    let temp = TempDir::new("it-wait-coexist");
    let tickets = vec![
        ticket("it-sig-a", "org/alpha", None, "IT: err A", "machine-a", 0),
        ticket("it-sig-b", "org/alpha", None, "IT: err B", "machine-a", 0),
    ];

    let outcome = sync_it_triage_waiting(
        temp.path(),
        &tickets,
        &["machine-a".to_string()],
        DEFAULT_MAX_TRIAGE_ATTEMPTS,
        3_000,
    )
    .expect("sync ok");
    assert_eq!(outcome.added, 2);

    let items = LocalItems::new(temp.path()).load().expect("load local");
    assert_eq!(items.len(), 2);
}

#[test]
fn manual_github_it_ticket_item_is_never_touched_by_bridge() {
    let temp = TempDir::new("it-wait-manual");
    let local = LocalItems::new(temp.path());
    let manual = Item {
        what: "org/alpha#55: Manual IT ticket".to_string(),
        why: "Labelled needs-ian.".to_string(),
        source: Source::ItTicket {
            repo: "org/alpha".to_string(),
            number: 55,
        },
        link: "https://github.com/org/alpha/issues/55".to_string(),
        action: "Open ticket".to_string(),
        since: 700,
    };
    local.add(manual.clone()).expect("add manual");

    let res = sync_it_triage_waiting(
        temp.path(),
        &[],
        &["machine-a".to_string(), "worker-b".to_string()],
        DEFAULT_MAX_TRIAGE_ATTEMPTS,
        800,
    )
    .expect("sync empty");
    assert_eq!(res.removed, 0);
    assert_eq!(local.load().unwrap(), vec![manual]);
}

#[test]
fn refuses_zero_attempts_and_invalid_signature_or_origin() {
    let temp = TempDir::new("it-wait-invalid");
    let valid = ticket("it-ok-1", "org/alpha", Some(1), "IT: ok", "machine-a", 0);
    assert!(matches!(
        sync_it_triage_waiting(temp.path(), &[valid], &[], 0, 100),
        Err(CoreError::Refused(_))
    ));

    let bad_sig = ticket("bad sig", "org/alpha", Some(1), "IT: bad", "machine-a", 0);
    assert!(matches!(
        classify_escalations(&[bad_sig], &[], DEFAULT_MAX_TRIAGE_ATTEMPTS),
        Err(CoreError::Refused(_))
    ));

    let bad_origin = ticket("it-ok-2", "org/alpha", Some(1), "IT: bad", "bad\norigin", 0);
    assert!(matches!(
        classify_escalations(&[bad_origin], &[], DEFAULT_MAX_TRIAGE_ATTEMPTS),
        Err(CoreError::Refused(_))
    ));
}

#[test]
fn carbon_duplicate_signature_in_batch_keeps_outcome_counts_consistent() {
    let temp = TempDir::new("it-wait-dup-batch");
    let tickets = vec![
        ticket(
            "it-dup-001",
            "org/alpha",
            Some(51),
            "IT: duplicate signature first",
            "machine-a",
            2,
        ),
        ticket(
            "it-dup-001",
            "org/alpha",
            Some(51),
            "IT: duplicate signature second",
            "machine-a",
            3,
        ),
    ];
    let available = vec!["machine-a".to_string(), "worker-b".to_string()];

    let outcome = sync_it_triage_waiting(
        temp.path(),
        &tickets,
        &available,
        DEFAULT_MAX_TRIAGE_ATTEMPTS,
        1_000,
    )
    .expect("sync ok");
    assert_eq!(outcome.escalated.len(), 1);
    assert_eq!(outcome.added, 1);
    assert_eq!(outcome.kept, 0);
    assert_eq!(outcome.escalated.len(), outcome.added + outcome.kept);
}
