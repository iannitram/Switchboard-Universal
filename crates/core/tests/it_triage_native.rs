use serde_json::json;
use switchboard_core::abilities::AbilitiesIndex;
use switchboard_core::fleet_errors::{FleetErrorRecord, ReasonRecord};
use switchboard_core::fleet_native::pick::{pick_next_job, NativeJobCandidate, PickDecision};
use switchboard_core::it::ItTicket;
use switchboard_core::it_triage::{
    error_signature, plan_it_tickets, plan_it_triage_jobs, IT_TRIAGE_KIND,
};
use switchboard_core::CoreError;

fn make_error_record(cmd: &[&str], stderr: &str, message: &str) -> FleetErrorRecord {
    FleetErrorRecord {
        command: cmd.iter().map(|s| (*s).to_string()).collect(),
        exit_code: Some(1),
        stderr: stderr.to_string(),
        reason: ReasonRecord::Exit,
        undo_note: None,
        message: message.to_string(),
    }
}

fn make_ticket(repo: &str, number: u64, title: &str, state: &str) -> ItTicket {
    ItTicket {
        repo: repo.to_string(),
        number,
        title: title.to_string(),
        state: state.to_string(),
        link: format!("https://github.com/{repo}/issues/{number}"),
    }
}

fn triage_abilities() -> AbilitiesIndex {
    AbilitiesIndex::from_json(&json!({
        "it-triage": {
            "label": "IT Triage",
            "needs": ["rust"],
            "request": false,
            "first": ["local", "codex"],
            "writes": false,
            "ok": {
                "local": { "model": "local-qwen" },
                "codex": { "model": "gpt-5-codex" }
            }
        }
    }))
    .expect("valid abilities index")
}

#[test]
fn error_signature_handles_utf8_and_control_chars() {
    let multibyte = "エラー発生:\t".to_string() + &"🚀".repeat(60);
    let rec = make_error_record(&["cargo", "check"], &multibyte, "fallback");
    let (key, title) = error_signature(&rec).expect("signature should succeed");
    assert!(key.starts_with("it-cargo-"));
    assert!(title.starts_with("IT: cargo check: "));
    assert!(!title.contains('\t'));
    assert!(!title.contains('\n'));
}

#[test]
fn error_signature_refuses_empty_command() {
    let empty = make_error_record(&[], "boom", "msg");
    assert!(matches!(
        error_signature(&empty),
        Err(CoreError::Refused(_))
    ));

    let blank = make_error_record(&["   "], "boom", "msg");
    assert!(matches!(
        error_signature(&blank),
        Err(CoreError::Refused(_))
    ));
}

#[test]
fn plan_it_tickets_groups_repeats_and_attaches_existing_open_issue() {
    let rec1 = make_error_record(
        &["git", "push"],
        "fatal: remote hung up\nmore",
        "push failed",
    );
    let rec2 = make_error_record(
        &["git", "push"],
        "fatal: remote hung up\nagain",
        "push failed",
    );
    let rec3 = make_error_record(&["cargo", "test"], "test foo failed", "test failed");

    let (_, expected_title) = error_signature(&rec1).expect("sig");
    let open = vec![
        make_ticket("org/alpha", 77, &expected_title, "open"),
        make_ticket("org/alpha", 78, "IT: cargo test: test foo failed", "closed"),
    ];

    let planned = plan_it_tickets(&[rec1, rec2, rec3], &open).expect("plan tickets");
    assert_eq!(planned.len(), 2);

    let git_ticket = planned
        .iter()
        .find(|t| t.title == expected_title)
        .expect("git ticket present");
    assert_eq!(git_ticket.repeat_count, 2);
    assert_eq!(git_ticket.existing_issue, Some(77));

    let cargo_ticket = planned
        .iter()
        .find(|t| t.title.contains("cargo test"))
        .expect("cargo ticket present");
    assert_eq!(cargo_ticket.repeat_count, 1);
    assert_eq!(cargo_ticket.existing_issue, None);
}

#[test]
fn plan_it_triage_jobs_sets_never_on_and_interoperates_with_pick_next_job() {
    let open = vec![
        make_ticket("org/alpha", 101, "IT: broken build", "open"),
        make_ticket("org/alpha", 101, "IT: duplicate", "open"),
        make_ticket("org/alpha", 102, "IT: already queued", "open"),
        make_ticket("org/alpha", 103, "IT: closed ticket", "closed"),
    ];

    let jobs: Vec<NativeJobCandidate> =
        plan_it_triage_jobs(&open, "Z13", &[102]).expect("planning triage jobs should succeed");
    assert_eq!(jobs.len(), 1);
    assert_eq!(jobs[0].id, "org/alpha#it-101");
    assert_eq!(jobs[0].kind, IT_TRIAGE_KIND);
    assert_eq!(jobs[0].never_on, vec!["strix-halo".to_string()]);
    assert!(jobs[0].not_on.is_empty());

    let abilities = triage_abilities();
    let needs = vec!["rust".to_string()];
    let lanes = vec!["local".to_string()];

    // strix-halo must never pick its own IT triage job, even outside quiet hours.
    let on_origin = pick_next_job("strix-halo", false, &needs, &lanes, &abilities, &jobs)
        .expect("pick on origin");
    assert_eq!(on_origin, PickDecision::EmptyQueue { exit_code: 4 });

    // Another machine (mac-mini) is allowed to pick the job.
    let on_peer =
        pick_next_job("mac-mini", false, &needs, &lanes, &abilities, &jobs).expect("pick on peer");
    assert_eq!(
        on_peer,
        PickDecision::Picked {
            job_id: "org/alpha#it-101".to_string(),
            lane: "local".to_string(),
            model: "local-qwen".to_string(),
        }
    );
}

#[test]
fn plan_it_triage_jobs_refuses_bad_origin_repo_and_zero_number() {
    let open = vec![make_ticket("org/alpha", 10, "IT: fail", "open")];
    assert!(matches!(
        plan_it_triage_jobs(&open, " ", &[]),
        Err(CoreError::Refused(_))
    ));
    assert!(matches!(
        plan_it_triage_jobs(
            &[make_ticket("badrepo", 10, "IT: fail", "open")],
            "Z13",
            &[]
        ),
        Err(CoreError::Refused(_))
    ));
    assert!(matches!(
        plan_it_triage_jobs(
            &[make_ticket("org/alpha", 0, "IT: fail", "open")],
            "Z13",
            &[]
        ),
        Err(CoreError::Refused(_))
    ));
}

#[test]
fn carbon_regression_dot_repos_multi_repo_dedup_and_symbol_command_slug() {
    for bad in ["./alpha", "org/.", "org/..", " org/alpha", "org/alpha "] {
        assert!(
            matches!(
                plan_it_triage_jobs(&[make_ticket(bad, 1, "IT: bad", "open")], "Z13", &[]),
                Err(CoreError::Refused(_))
            ),
            "expected Refused for repo {bad:?}"
        );
    }

    let multi = vec![
        make_ticket("org/alpha", 101, "IT: alpha", "open"),
        make_ticket("org/beta", 101, "IT: beta", "open"),
    ];
    let jobs = plan_it_triage_jobs(&multi, "Z13", &[]).expect("multi-repo #101 allowed");
    assert_eq!(jobs.len(), 2);
    assert_eq!(jobs[0].id, "org/alpha#it-101");
    assert_eq!(jobs[1].id, "org/beta#it-101");

    let sym = make_error_record(&["---"], "failed", "failed");
    let (key, _) = error_signature(&sym).expect("symbol command signature");
    assert!(key.starts_with("it-cmd-"), "got {key}");
}
