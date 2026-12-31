//! IT-2, IT-3, WAIT-1: live IT triage dispatcher wiring `it::open_tickets`,
//! `it::triage_job`, `it_triage::{plan_it_tickets, plan_it_triage_jobs}`, and
//! `it_waiting::{classify_escalations, sync_it_triage_waiting}` into one pure-Rust
//! orchestration seam (`switchboard it-triage`).

use std::collections::BTreeSet;
use std::path::Path;

use serde::Serialize;
use serde_json::Value;

use crate::abilities::canon_machine;
use crate::clock::UnixSeconds;
use crate::fleet_errors::FleetErrorRecord;
use crate::fleet_native::pick::NativeJobCandidate;
use crate::github::RepoSnapshot;
use crate::it::{self, ItTicket};
use crate::it_triage::{self, PlannedItTicket};
use crate::it_waiting::{self, TriageCandidateTicket, TriageWaitingSyncOutcome};
use crate::CoreError;

/// Inputs to plan IT ticket deduplication and origin-excluded `it-triage` jobs.
#[derive(Debug, Clone)]
pub struct ItDispatchPlanInput<'a> {
    pub error_records: &'a [FleetErrorRecord],
    pub snapshots: &'a [RepoSnapshot],
    pub origin_machine: &'a str,
    pub already_queued_issues: &'a [u64],
    pub pipeline_has_never_on: bool,
}

/// Planned IT tickets, legacy `fleet` JSON triage jobs, and native `fleet-rust` triage jobs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ItDispatchPlanReport {
    pub canonical_origin: String,
    pub open_tickets: Vec<ItTicket>,
    pub planned_tickets: Vec<PlannedItTicket>,
    pub legacy_triage_jobs: Vec<Value>,
    pub native_triage_jobs: Vec<NativeJobCandidate>,
}

fn validate_origin_machine(origin_machine: &str) -> Result<String, CoreError> {
    if origin_machine.trim().is_empty() || origin_machine.chars().any(char::is_control) {
        let msg = format!("invalid origin machine: {origin_machine:?}");
        return Err(CoreError::Refused(msg));
    }
    let canon = canon_machine(origin_machine);
    if canon.trim().is_empty() || canon.chars().any(char::is_control) {
        let msg = format!("origin machine canonicalized to empty string: {origin_machine:?}");
        return Err(CoreError::Refused(msg));
    }
    Ok(canon)
}

/// Discovers open `it`-labelled tickets across `input.snapshots`, deduplicates
/// `input.error_records` against them, and builds both `it::triage_job` payloads
/// and `it_triage::plan_it_triage_jobs` candidates with `never_on: [canonical_origin]`.
pub fn plan_it_dispatch(
    input: &ItDispatchPlanInput<'_>,
) -> Result<ItDispatchPlanReport, CoreError> {
    let canonical_origin = validate_origin_machine(input.origin_machine)?;
    let open_tickets = it::open_tickets(input.snapshots);
    let planned_tickets = it_triage::plan_it_tickets(input.error_records, &open_tickets)?;

    let queued_set: BTreeSet<u64> = input.already_queued_issues.iter().copied().collect();
    let dedup_queued: Vec<u64> = queued_set.iter().copied().collect();

    let mut legacy_triage_jobs = Vec::new();
    let mut seen_tickets: BTreeSet<(String, u64)> = BTreeSet::new();
    for ticket in &open_tickets {
        if ticket.number == 0 {
            let repo = &ticket.repo;
            let msg = format!("invalid IT ticket number 0 in repo '{repo}'");
            return Err(CoreError::Refused(msg));
        }
        if queued_set.contains(&ticket.number) {
            continue;
        }
        if !seen_tickets.insert((ticket.repo.clone(), ticket.number)) {
            continue;
        }
        if let Some(job) = it::triage_job(
            ticket.number,
            &canonical_origin,
            input.pipeline_has_never_on,
        ) {
            legacy_triage_jobs.push(job);
        }
    }

    let native_triage_jobs = if input.pipeline_has_never_on {
        it_triage::plan_it_triage_jobs(&open_tickets, &canonical_origin, &dedup_queued)?
    } else {
        Vec::new()
    };

    Ok(ItDispatchPlanReport {
        canonical_origin,
        open_tickets,
        planned_tickets,
        legacy_triage_jobs,
        native_triage_jobs,
    })
}

/// Evaluates or synchronizes IT triage escalations into `<data_dir>/waiting/local.json`.
///
/// When `dry_run` is `true`, classifies escalations without touching disk.
pub fn dispatch_it_waiting_sync(
    data_dir: &Path,
    candidates: &[TriageCandidateTicket],
    available_machines: &[String],
    max_triage_attempts: u32,
    now: UnixSeconds,
    dry_run: bool,
) -> Result<TriageWaitingSyncOutcome, CoreError> {
    for machine in available_machines {
        if machine.chars().any(char::is_control) {
            let msg = format!("invalid available machine name: {machine:?}");
            return Err(CoreError::Refused(msg));
        }
    }
    if dry_run {
        let escalated = it_waiting::classify_escalations(
            candidates,
            available_machines,
            max_triage_attempts,
        )?;
        return Ok(TriageWaitingSyncOutcome {
            escalated,
            added: 0,
            kept: 0,
            removed: 0,
        });
    }
    it_waiting::sync_it_triage_waiting(
        data_dir,
        candidates,
        available_machines,
        max_triage_attempts,
        now,
    )
}
