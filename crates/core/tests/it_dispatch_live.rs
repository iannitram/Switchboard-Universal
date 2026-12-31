use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use switchboard_core::fleet::FleetErrorReason;
use switchboard_core::fleet_errors::FleetErrorRecord;
use switchboard_core::github::{Issue, RepoSnapshot};
use switchboard_core::it_dispatch::{
    dispatch_it_waiting_sync, plan_it_dispatch, ItDispatchPlanInput,
};
use switchboard_core::it_waiting::{
    EscalationReason, TriageCandidateTicket, DEFAULT_MAX_TRIAGE_ATTEMPTS,
};
use switchboard_core::waiting::LocalItems;
use switchboard_core::CoreError;

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn temp_dir(prefix: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("{prefix}-{}-{n}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn sample_error() -> FleetErrorRecord {
    FleetErrorRecord {
        at: 1_700_000_000,
        command: vec!["fleet.py".to_string(), "budget".to_string()],
        exit_code: Some(1),
        stderr: "connection reset by peer".to_string(),
        reason: FleetErrorReason::Exit,
        message: "fleet budget failed".to_string(),
    }
}

fn sample_snapshot() -> RepoSnapshot {
    RepoSnapshot {
        repo: "org/pipeline".to_string(),
        issues: vec![
            Issue {
                number: 101,
                title: "IT: fleet.py budget: connection reset by peer".to_string(),
                state: "open".to_string(),
                labels: vec!["it".to_string()],
                milestone: None,
                body: String::new(),
                closed_by_pr: None,
            },
            Issue {
                number: 102,
                title: "IT: gh auth status: token expired".to_string(),
                state: "open".to_string(),
                labels: vec!["it".to_string()],
                milestone: None,
                body: String::new(),
                closed_by_pr: None,
            },
        ],
        ..RepoSnapshot::default()
    }
}

#[test]
fn plan_it_dispatch_wires_triage_job_and_native_never_on_exclusion() {
    let errors = [sample_error()];
    let snaps = [sample_snapshot()];
    let report = plan_it_dispatch(&ItDispatchPlanInput {
        error_records: &errors,
        snapshots: &snaps,
        origin_machine: "Worker_Box_1",
        already_queued_issues: &[102],
        pipeline_has_never_on: true,
    })
    .expect("plan dispatch");

    assert_eq!(report.canonical_origin, "worker-box-1");
    assert_eq!(report.open_tickets.len(), 2);
    assert_eq!(report.planned_tickets.len(), 1);
    assert_eq!(report.planned_tickets[0].existing_issue, Some(101));

    assert_eq!(report.legacy_triage_jobs.len(), 1);
    assert_eq!(report.legacy_triage_jobs[0]["kind"], "it-triage");
    assert_eq!(report.legacy_triage_jobs[0]["ticket"], 101);
    assert_eq!(report.legacy_triage_jobs[0]["never_on"][0], "worker-box-1");

    assert_eq!(report.native_triage_jobs.len(), 1);
    assert_eq!(report.native_triage_jobs[0].id, "org/pipeline#it-101");
    assert_eq!(report.native_triage_jobs[0].never_on, vec!["worker-box-1"]);
    assert!(report.native_triage_jobs[0].not_on.is_empty());

    let no_never_on = plan_it_dispatch(&ItDispatchPlanInput {
        error_records: &errors,
        snapshots: &snaps,
        origin_machine: "Worker_Box_1",
        already_queued_issues: &[],
        pipeline_has_never_on: false,
    })
    .expect("plan without never_on");
    assert!(no_never_on.legacy_triage_jobs.is_empty());
    assert!(no_never_on.native_triage_jobs.is_empty());
}

#[test]
fn carbon_it_dispatch_dry_run_writes_nothing_and_rejects_bad_machine() {
    let dir = temp_dir("sw-it-dispatch-dry");
    let candidates = vec![TriageCandidateTicket {
        signature_key: "it-fleet-0123456789abcdef".to_string(),
        repo: "org/pipeline".to_string(),
        issue_number: Some(101),
        title: "IT: fleet.py budget".to_string(),
        origin_machine: "worker-a".to_string(),
        failed_attempts: 0,
    }];
    let peers = vec!["worker-a".to_string()];

    let dry = dispatch_it_waiting_sync(
        &dir,
        &candidates,
        &peers,
        DEFAULT_MAX_TRIAGE_ATTEMPTS,
        1_800_000_000,
        true,
    )
    .expect("dry run");
    assert_eq!(dry.escalated.len(), 1);
    assert_eq!(
        dry.escalated[0].reason,
        EscalationReason::UnroutableNoEligibleMachine
    );
    assert!(!dir.join("waiting").join("local.json").exists());

    let live = dispatch_it_waiting_sync(
        &dir,
        &candidates,
        &peers,
        DEFAULT_MAX_TRIAGE_ATTEMPTS,
        1_800_000_000,
        false,
    )
    .expect("live sync");
    assert_eq!(live.added, 1);
    let stored = LocalItems::new(&dir).load().expect("load local");
    assert_eq!(stored.len(), 1);

    let bad = plan_it_dispatch(&ItDispatchPlanInput {
        error_records: &[],
        snapshots: &[],
        origin_machine: "bad\x07machine",
        already_queued_issues: &[],
        pipeline_has_never_on: true,
    });
    assert!(matches!(bad, Err(CoreError::Refused(_))));
    let _ = fs::remove_dir_all(&dir);
}
