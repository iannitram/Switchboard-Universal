//! Wake-then-pull relay protocol (ADR 0001).
//!
//! Switchboard writes queued jobs to `fleet-state` and sends only a minimal
//! wake ping carrying no command. The relay pulls pending jobs itself, checks
//! each job kind against `actions.json` (`AbilitiesIndex`), refuses any raw
//! shell payload, honours `never_on` machine exclusions, verifies required
//! `needs`, and dispatches valid jobs through [`RelayJobRunner`].

use std::collections::{BTreeSet, VecDeque};

use serde::{Deserialize, Serialize};

use crate::abilities::{canon_machine, AbilitiesIndex};
use crate::clock::UnixSeconds;
use crate::CoreError;

/// Minimal wake notification.
///
/// Uses `#[serde(deny_unknown_fields)]` so any payload carrying `command`,
/// `cmd`, `shell`, `args`, or any unexpected field is strictly rejected.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WakePing {
    pub sender: String,
    pub sent_at: UnixSeconds,
    pub nonce: String,
}

/// Parses and validates a JSON wake ping payload.
///
/// Rejects unknown fields (including command-bearing payloads), empty
/// `sender`/`nonce` values, and control characters.
pub fn parse_wake_ping(raw_json: &str) -> Result<WakePing, CoreError> {
    let ping: WakePing = serde_json::from_str(raw_json)
        .map_err(|err| CoreError::Refused(format!("invalid wake ping: {err}")))?;

    validate_token("sender", &ping.sender)?;
    validate_token("nonce", &ping.nonce)?;

    Ok(ping)
}

fn validate_token(field: &str, value: &str) -> Result<(), CoreError> {
    if value.trim().is_empty() {
        return Err(CoreError::Refused(format!(
            "wake ping field `{field}` must not be empty"
        )));
    }
    if value.chars().any(char::is_control) {
        return Err(CoreError::Refused(format!(
            "wake ping field `{field}` must not contain control characters"
        )));
    }
    Ok(())
}

/// Bounded replay and timestamp-skew guard for incoming wake pings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WakeInbox {
    pub max_skew_seconds: i64,
    pub max_seen_nonces: usize,
    seen_order: VecDeque<String>,
    seen_set: BTreeSet<String>,
}

impl WakeInbox {
    /// Creates a new inbox with the given maximum clock skew (in seconds) and
    /// bounded nonce history capacity.
    #[must_use]
    pub fn new(max_skew_seconds: i64, max_seen_nonces: usize) -> Self {
        Self {
            max_skew_seconds: max_skew_seconds.max(0),
            max_seen_nonces,
            seen_order: VecDeque::new(),
            seen_set: BTreeSet::new(),
        }
    }

    /// Evaluates a wake ping against the clock skew window and seen nonces.
    ///
    /// - Returns `Err(CoreError::Refused(_))` if `sent_at` is outside
    ///   `max_skew_seconds` of `now`.
    /// - Returns `Ok(false)` if `nonce` has already been seen.
    /// - Returns `Ok(true)` if the ping is fresh and records its nonce.
    pub fn accept(&mut self, ping: &WakePing, now: UnixSeconds) -> Result<bool, CoreError> {
        validate_token("sender", &ping.sender)?;
        validate_token("nonce", &ping.nonce)?;

        let skew = now.saturating_sub(ping.sent_at).saturating_abs();
        if skew > self.max_skew_seconds {
            return Err(CoreError::Refused(format!(
                "wake ping timestamp outside allowed skew window ({skew}s > {}s)",
                self.max_skew_seconds
            )));
        }

        if self.seen_set.contains(&ping.nonce) {
            return Ok(false);
        }

        if self.max_seen_nonces > 0 {
            self.seen_set.insert(ping.nonce.clone());
            self.seen_order.push_back(ping.nonce.clone());
            while self.seen_order.len() > self.max_seen_nonces {
                if let Some(evicted) = self.seen_order.pop_front() {
                    self.seen_set.remove(&evicted);
                }
            }
        }

        Ok(true)
    }
}

/// Pending job pulled by the relay from `fleet-state`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QueuedRelayJob {
    pub id: String,
    pub kind: String,
    pub repo: String,
    #[serde(default)]
    pub issue: Option<u64>,
    #[serde(default)]
    pub never_on: Vec<String>,
    #[serde(default)]
    pub needs: Vec<String>,
    #[serde(default)]
    pub raw_shell: Option<String>,
}

/// Source from which the relay pulls queued jobs after receiving a wake ping.
pub trait RelayJobSource {
    fn pull_pending_jobs(&self) -> Result<Vec<QueuedRelayJob>, CoreError>;
}

/// Runner responsible for executing validated jobs through `fleet run`.
pub trait RelayJobRunner {
    fn run_fleet_job(&self, job: &QueuedRelayJob) -> Result<i32, CoreError>;
}

/// Per-job decision recorded while handling a wake-then-pull cycle.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RelayDecision {
    Executed {
        job_id: String,
        exit_code: i32,
    },
    SkippedExcludedMachine {
        job_id: String,
    },
    SkippedUnmetNeeds {
        job_id: String,
        missing: Vec<String>,
    },
    RejectedUnknownKind {
        job_id: String,
        kind: String,
    },
    RejectedRawShell {
        job_id: String,
    },
}

/// Pulls pending jobs, enforces ADR 0001 safety checks, and executes eligible jobs.
pub fn handle_wake_and_pull(
    this_machine: &str,
    abilities: &AbilitiesIndex,
    available_needs: &[String],
    source: &dyn RelayJobSource,
    runner: &dyn RelayJobRunner,
) -> Result<Vec<RelayDecision>, CoreError> {
    let canon_this = canon_machine(this_machine);
    if canon_this.trim().is_empty() || canon_this.chars().any(char::is_control) {
        return Err(CoreError::Refused(
            "relay this_machine identifier must not be empty".to_string(),
        ));
    }
    let available: BTreeSet<&str> = available_needs
        .iter()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect();

    let jobs = source.pull_pending_jobs()?;
    let mut decisions = Vec::with_capacity(jobs.len());

    for job in jobs {
        if job.id.trim().is_empty() || job.repo.trim().is_empty() {
            return Err(CoreError::Refused(
                "queued relay job id and repo must not be empty".to_string(),
            ));
        }
        if job.raw_shell.is_some() {
            decisions.push(RelayDecision::RejectedRawShell { job_id: job.id });
            continue;
        }

        let Some(ability) = abilities.entries.iter().find(|entry| entry.id == job.kind) else {
            decisions.push(RelayDecision::RejectedUnknownKind {
                job_id: job.id,
                kind: job.kind,
            });
            continue;
        };

        if job
            .never_on
            .iter()
            .any(|machine| canon_machine(machine) == canon_this)
        {
            decisions.push(RelayDecision::SkippedExcludedMachine { job_id: job.id });
            continue;
        }

        let missing: Vec<String> = ability
            .needs
            .iter()
            .chain(job.needs.iter())
            .map(|need| need.trim())
            .filter(|need| !need.is_empty() && !available.contains(need))
            .map(ToOwned::to_owned)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();

        if !missing.is_empty() {
            decisions.push(RelayDecision::SkippedUnmetNeeds {
                job_id: job.id,
                missing,
            });
            continue;
        }

        let exit_code = runner.run_fleet_job(&job)?;
        decisions.push(RelayDecision::Executed {
            job_id: job.id,
            exit_code,
        });
    }

    Ok(decisions)
}
