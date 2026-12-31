//! IT triage escalation and `Waiting on you` synchronizer (`IT-3`, `WAIT-1`, `WAIT-3`).
//!
//! When an IT ticket cannot be auto-triaged—either because zero eligible
//! non-origin machines exist (`UnroutableNoEligibleMachine`) or because failed
//! triage attempts reached `max_triage_attempts` (`MaxTriageAttemptsReached`)—
//! syncs deterministic [`waiting::Item`] entries into `<data_dir>/waiting/local.json`
//! using [`waiting::Source::ItTicket`] and a deterministic `it-triage:<signature_key>`
//! link prefix.
//!
//! Preserves original `since` timestamps across repeated sync ticks, removes
//! resolved escalations cleanly, and never touches unrelated `LocalItems`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::abilities::canon_machine;
use crate::clock::UnixSeconds;
use crate::waiting::{Item, LocalItems, Source};
use crate::CoreError;

/// Default number of failed IT triage attempts before escalating to the owner.
pub const DEFAULT_MAX_TRIAGE_ATTEMPTS: u32 = 2;

/// Deterministic link prefix identifying waiting items managed by this bridge.
pub const IT_TRIAGE_LINK_PREFIX: &str = "it-triage:";

/// Why an IT triage ticket was escalated to `Waiting on you`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EscalationReason {
    UnroutableNoEligibleMachine,
    MaxTriageAttemptsReached,
}

/// Active IT ticket state evaluated for triage escalation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TriageCandidateTicket {
    pub signature_key: String,
    pub repo: String,
    pub issue_number: Option<u64>,
    pub title: String,
    pub origin_machine: String,
    pub failed_attempts: u32,
}

/// Ticket classified as needing owner intervention.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EscalatedTriageTicket {
    pub ticket: TriageCandidateTicket,
    pub reason: EscalationReason,
}

/// Summary of one `sync_it_triage_waiting` pass against `local.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TriageWaitingSyncOutcome {
    pub escalated: Vec<EscalatedTriageTicket>,
    pub added: usize,
    pub kept: usize,
    pub removed: usize,
}

/// Returns the deterministic waiting item link for `signature_key`.
#[must_use]
pub fn triage_waiting_link(signature_key: &str) -> String {
    format!("{IT_TRIAGE_LINK_PREFIX}{signature_key}")
}

/// Returns `true` when `item` is an IT triage escalation managed by this bridge.
#[must_use]
pub fn is_it_triage_waiting_item(item: &Item) -> bool {
    matches!(item.source, Source::ItTicket { .. }) && item.link.starts_with(IT_TRIAGE_LINK_PREFIX)
}

fn validate_ticket(ticket: &TriageCandidateTicket) -> Result<String, CoreError> {
    if ticket.signature_key.is_empty()
        || ticket.signature_key != ticket.signature_key.trim()
        || ticket
            .signature_key
            .chars()
            .any(|c| c.is_control() || c.is_whitespace())
    {
        return Err(CoreError::Refused(format!(
            "invalid IT triage signature_key: {:?}",
            ticket.signature_key
        )));
    }
    if ticket.origin_machine.trim().is_empty()
        || ticket.origin_machine.chars().any(char::is_control)
    {
        return Err(CoreError::Refused(format!(
            "invalid IT triage origin_machine: {:?}",
            ticket.origin_machine
        )));
    }
    let canon_origin = canon_machine(&ticket.origin_machine);
    if canon_origin.trim().is_empty() {
        return Err(CoreError::Refused(format!(
            "IT triage origin_machine canonicalized to empty: {:?}",
            ticket.origin_machine
        )));
    }
    if ticket.title.trim().is_empty() {
        return Err(CoreError::Refused(format!(
            "IT triage ticket title must not be empty for signature {:?}",
            ticket.signature_key
        )));
    }
    Ok(canon_origin)
}

/// Classifies which candidate tickets must escalate to `Waiting on you`.
///
/// # Errors
/// Returns [`CoreError::Refused`] if `max_triage_attempts == 0` or any ticket
/// has an invalid `signature_key`, `origin_machine`, or empty `title`.
pub fn classify_escalations(
    tickets: &[TriageCandidateTicket],
    available_machines: &[String],
    max_triage_attempts: u32,
) -> Result<Vec<EscalatedTriageTicket>, CoreError> {
    if max_triage_attempts == 0 {
        return Err(CoreError::Refused(
            "max_triage_attempts must be greater than zero".to_string(),
        ));
    }

    let canon_available: BTreeSet<String> = available_machines
        .iter()
        .map(|m| canon_machine(m))
        .filter(|m| !m.trim().is_empty())
        .collect();

    let mut seen_sigs = BTreeSet::new();
    let mut escalated = Vec::new();
    for ticket in tickets {
        let canon_origin = validate_ticket(ticket)?;
        if !seen_sigs.insert(ticket.signature_key.clone()) {
            continue;
        }
        let has_eligible = canon_available.iter().any(|m| m != &canon_origin);
        let reason = if !has_eligible {
            Some(EscalationReason::UnroutableNoEligibleMachine)
        } else if ticket.failed_attempts >= max_triage_attempts {
            Some(EscalationReason::MaxTriageAttemptsReached)
        } else {
            None
        };

        if let Some(reason) = reason {
            escalated.push(EscalatedTriageTicket {
                ticket: ticket.clone(),
                reason,
            });
        }
    }

    Ok(escalated)
}

fn build_waiting_item(
    esc: &EscalatedTriageTicket,
    max_triage_attempts: u32,
    since: UnixSeconds,
) -> Item {
    let ticket = &esc.ticket;
    let what = match ticket.issue_number {
        Some(num) => format!("{}#{num}: {}", ticket.repo, ticket.title),
        None => format!("IT triage: {}", ticket.title),
    };
    let why = match esc.reason {
        EscalationReason::UnroutableNoEligibleMachine => format!(
            "No eligible non-origin machine is available to triage errors from '{}' (signature {}).",
            ticket.origin_machine, ticket.signature_key
        ),
        EscalationReason::MaxTriageAttemptsReached => format!(
            "IT triage failed {} time(s) (limit {max_triage_attempts}) for signature {}.",
            ticket.failed_attempts, ticket.signature_key
        ),
    };
    Item {
        what,
        why,
        source: Source::ItTicket {
            repo: ticket.repo.clone(),
            number: ticket.issue_number.unwrap_or(0),
        },
        link: triage_waiting_link(&ticket.signature_key),
        action: "Open ticket".to_string(),
        since,
    }
}

/// Synchronizes escalated IT triage tickets into `<data_dir>/waiting/local.json`.
///
/// - Preserves original `since` timestamps when an already-escalated signature
///   remains unresolved.
/// - Removes previously escalated `it-triage:` items whose signatures are no
///   longer active/escalated.
/// - Leaves all unrelated `LocalItems` completely untouched.
pub fn sync_it_triage_waiting(
    data_dir: &Path,
    tickets: &[TriageCandidateTicket],
    available_machines: &[String],
    max_triage_attempts: u32,
    now: UnixSeconds,
) -> Result<TriageWaitingSyncOutcome, CoreError> {
    let escalated = classify_escalations(tickets, available_machines, max_triage_attempts)?;
    let local = LocalItems::new(data_dir);

    let mut added = 0usize;
    let mut kept = 0usize;
    let mut removed = 0usize;

    local.change(|items| {
        let mut existing_triage: BTreeMap<String, Item> = BTreeMap::new();
        let mut retained: Vec<Item> = Vec::with_capacity(items.len());

        for item in items.drain(..) {
            if is_it_triage_waiting_item(&item) {
                existing_triage.insert(item.link.clone(), item);
            } else {
                retained.push(item);
            }
        }

        let mut next_triage_items: Vec<Item> = Vec::with_capacity(escalated.len());
        let mut seen_links: BTreeSet<String> = BTreeSet::new();
        let mut updated_any = false;

        for esc in &escalated {
            let link = triage_waiting_link(&esc.ticket.signature_key);
            if !seen_links.insert(link.clone()) {
                continue;
            }
            if let Some(old) = existing_triage.remove(&link) {
                let next_item = build_waiting_item(esc, max_triage_attempts, old.since);
                if next_item != old {
                    updated_any = true;
                }
                next_triage_items.push(next_item);
                kept += 1;
            } else {
                next_triage_items.push(build_waiting_item(esc, max_triage_attempts, now));
                added += 1;
            }
        }

        removed = existing_triage.len();
        retained.extend(next_triage_items);
        *items = retained;

        added > 0 || removed > 0 || updated_any
    })?;

    Ok(TriageWaitingSyncOutcome {
        escalated,
        added,
        kept,
        removed,
    })
}
