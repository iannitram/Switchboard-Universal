//! Native IT triage ticket deduplication and job planning (`IT-2`, `IT-3`).
//!
//! Normalizes fleet error signatures safely across UTF-8 boundaries, groups
//! repeated failures onto existing open tickets, and plans triage jobs that
//! never run on the failing origin machine (`never_on`).

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::abilities::canon_machine;
use crate::fleet_errors::FleetErrorRecord;
use crate::fleet_native::pick::NativeJobCandidate;
use crate::it::ItTicket;
use crate::CoreError;

/// Job kind assigned to native IT triage jobs.
pub const IT_TRIAGE_KIND: &str = "it-triage";

const MAX_CMD_CHARS: usize = 48;
const MAX_SUMMARY_CHARS: usize = 96;

/// Planned IT ticket derived from one or more matching [`FleetErrorRecord`]s.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlannedItTicket {
    pub signature_key: String,
    pub title: String,
    pub body: String,
    pub repeat_count: usize,
    pub existing_issue: Option<u64>,
}

fn sanitize_and_collapse(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut prev_space = true;
    for ch in input.chars() {
        if ch.is_control() || ch.is_whitespace() {
            if !prev_space {
                out.push(' ');
                prev_space = true;
            }
        } else {
            out.push(ch);
            prev_space = false;
        }
    }
    if out.ends_with(' ') {
        out.pop();
    }
    out
}

fn truncate_chars(input: &str, max_chars: usize) -> String {
    if input.chars().count() <= max_chars {
        return input.to_string();
    }
    input.chars().take(max_chars).collect()
}

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

fn validate_repo(repo: &str) -> Result<(), CoreError> {
    if repo != repo.trim() {
        return Err(CoreError::Refused(format!(
            "invalid repo identifier '{repo}'; leading or trailing whitespace is not allowed"
        )));
    }
    let mut parts = repo.split('/');
    let owner = parts.next().unwrap_or("");
    let name = parts.next().unwrap_or("");
    let bad_seg = |s: &str| s.is_empty() || s == "." || s == "..";
    if bad_seg(owner)
        || bad_seg(name)
        || parts.next().is_some()
        || repo.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return Err(CoreError::Refused(format!(
            "invalid repo identifier '{repo}'; expected owner/name"
        )));
    }
    Ok(())
}

/// Computes a deterministic `(signature_key, title)` pair for a fleet error.
///
/// Refuses records with an empty command vector or empty first command token.
/// Truncation always occurs on UTF-8 character boundaries.
pub fn error_signature(record: &FleetErrorRecord) -> Result<(String, String), CoreError> {
    let first = record
        .command
        .first()
        .map(|s| sanitize_and_collapse(s))
        .unwrap_or_default();
    if first.is_empty() {
        return Err(CoreError::Refused(
            "fleet error record command must not be empty".to_string(),
        ));
    }

    let joined_cmd = record
        .command
        .iter()
        .map(|tok| sanitize_and_collapse(tok))
        .filter(|tok| !tok.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    let cmd_summary = truncate_chars(&joined_cmd, MAX_CMD_CHARS);

    let first_stderr = record
        .stderr
        .lines()
        .map(sanitize_and_collapse)
        .find(|line| !line.is_empty());

    let detail = if let Some(line) = first_stderr {
        line
    } else {
        let msg = sanitize_and_collapse(&record.message);
        if !msg.is_empty() {
            msg
        } else {
            sanitize_and_collapse(&format!("{:?}", record.reason))
        }
    };
    let detail_summary = truncate_chars(&detail, MAX_SUMMARY_CHARS);
    let title = format!("IT: {cmd_summary}: {detail_summary}");

    let normalized_for_hash = format!(
        "{}\n{}",
        cmd_summary.to_ascii_lowercase(),
        detail_summary.to_ascii_lowercase()
    );
    let hash = fnv1a_64(normalized_for_hash.as_bytes());
    let slug: String = first
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .take(24)
        .collect();
    let trimmed_slug = slug.trim_matches('-');
    let final_slug = if trimmed_slug.is_empty() {
        "cmd"
    } else {
        trimmed_slug
    };
    let signature_key = format!("it-{final_slug}-{hash:016x}");

    Ok((signature_key, title))
}

/// Groups `records` by signature (`IT-2`) and matches open tickets by exact title.
pub fn plan_it_tickets(
    records: &[FleetErrorRecord],
    open_tickets: &[ItTicket],
) -> Result<Vec<PlannedItTicket>, CoreError> {
    let mut open_by_title: BTreeMap<String, u64> = BTreeMap::new();
    for ticket in open_tickets {
        if ticket.state.trim().eq_ignore_ascii_case("open") {
            open_by_title
                .entry(ticket.title.trim().to_string())
                .or_insert(ticket.number);
        }
    }

    let mut grouped: BTreeMap<String, (PlannedItTicket, Option<i32>, String)> = BTreeMap::new();
    for record in records {
        let (signature_key, title) = error_signature(record)?;
        let existing_issue = open_by_title.get(title.trim()).copied();

        if let Some((entry, _, _)) = grouped.get_mut(&signature_key) {
            entry.repeat_count = entry.repeat_count.saturating_add(1);
            if entry.existing_issue.is_none() {
                entry.existing_issue = existing_issue;
            }
        } else {
            let cmd = sanitize_and_collapse(&record.command.join(" "));
            let stderr_excerpt = truncate_chars(
                &sanitize_and_collapse(&record.stderr),
                MAX_SUMMARY_CHARS * 2,
            );
            let planned = PlannedItTicket {
                signature_key: signature_key.clone(),
                title,
                body: String::new(),
                repeat_count: 1,
                existing_issue,
            };
            let detail_line = if stderr_excerpt.is_empty() {
                sanitize_and_collapse(&record.message)
            } else {
                stderr_excerpt
            };
            grouped.insert(
                signature_key,
                (planned, record.exit_code, format!("{cmd}\n{detail_line}")),
            );
        }
    }

    let mut result = Vec::with_capacity(grouped.len());
    for (_, (mut ticket, exit_code, snippet)) in grouped {
        let exit_text = match exit_code {
            Some(code) => code.to_string(),
            None => "unknown".to_string(),
        };
        ticket.body = format!(
            "Signature: `{}`\nRepeats: {}\nExit code: {}\n\n{}\n",
            ticket.signature_key, ticket.repeat_count, exit_text, snippet
        );
        result.push(ticket);
    }
    Ok(result)
}

/// Plans native IT triage jobs for open tickets not already queued (`IT-3`).
///
/// The canonicalized `origin_machine` is placed in `never_on` so the failing
/// machine never picks its own triage job at any hour. `not_on` is always empty.
pub fn plan_it_triage_jobs(
    open_tickets: &[ItTicket],
    origin_machine: &str,
    already_queued_issues: &[u64],
) -> Result<Vec<NativeJobCandidate>, CoreError> {
    if origin_machine.trim().is_empty() || origin_machine.chars().any(char::is_control) {
        return Err(CoreError::Refused(format!(
            "invalid origin machine: {origin_machine:?}"
        )));
    }
    let canon_origin = canon_machine(origin_machine);
    if canon_origin.trim().is_empty() {
        return Err(CoreError::Refused(format!(
            "origin machine canonicalized to empty string: {origin_machine:?}"
        )));
    }

    let queued: BTreeSet<u64> = already_queued_issues.iter().copied().collect();
    let mut seen_keys: BTreeSet<(String, u64)> = BTreeSet::new();
    let mut jobs = Vec::new();

    for ticket in open_tickets {
        validate_repo(&ticket.repo)?;
        if ticket.number == 0 {
            return Err(CoreError::Refused(format!(
                "invalid IT ticket number 0 in repo '{}'",
                ticket.repo
            )));
        }
        if !ticket.state.trim().eq_ignore_ascii_case("open") {
            continue;
        }
        if queued.contains(&ticket.number)
            || !seen_keys.insert((ticket.repo.clone(), ticket.number))
        {
            continue;
        }
        jobs.push(NativeJobCandidate {
            id: format!("{}#it-{}", ticket.repo, ticket.number),
            kind: IT_TRIAGE_KIND.to_string(),
            repo: ticket.repo.clone(),
            needs: Vec::new(),
            never_on: vec![canon_origin.clone()],
            not_on: Vec::new(),
        });
    }

    Ok(jobs)
}
