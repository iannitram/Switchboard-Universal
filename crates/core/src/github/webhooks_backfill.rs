//! Startup and nightly GitHub webhook backfill reconciler healing drifted
//! [`RepoSnapshot`]s and emitting `fleet-state` [`TreeEdit`]s.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::clock::UnixSeconds;
use crate::github::snapshot::RepoSnapshot;
use crate::github::webhooks::{backfill_due, shared_snapshot_tree_edit};
use crate::unit::lease::TreeEdit;
use crate::CoreError;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackfillCursor {
    pub last_backfill_at: Option<UnixSeconds>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SnapshotDrift {
    pub missing_from_webhooks: bool,
    pub archived_changed: bool,
    pub issues_drifted: bool,
    pub pulls_drifted: bool,
    pub milestones_drifted: bool,
    pub labels_drifted: bool,
    pub docs_drifted: bool,
    pub partial_drifted: bool,
}

impl SnapshotDrift {
    #[must_use]
    pub fn has_drift(&self) -> bool {
        self.missing_from_webhooks
            || self.archived_changed
            || self.issues_drifted
            || self.pulls_drifted
            || self.milestones_drifted
            || self.labels_drifted
            || self.docs_drifted
            || self.partial_drifted
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RepoReconcileStatus {
    InSync,
    Healed,
    SkippedStalePoll,
    SkippedPartialPoll,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RepoReconcileOutcome {
    pub repo: String,
    pub status: RepoReconcileStatus,
    pub drift: SnapshotDrift,
    pub snapshot: RepoSnapshot,
    pub tree_edit: Option<TreeEdit>,
}

fn canonicalize_snapshot(snap: &RepoSnapshot) -> Result<RepoSnapshot, CoreError> {
    let mut out = snap.clone();
    let mut seen_issues = BTreeSet::new();
    for issue in &out.issues {
        if issue.number == 0 || !seen_issues.insert(issue.number) {
            return Err(CoreError::Refused(format!(
                "invalid or duplicate issue number {} in snapshot `{}`",
                issue.number, snap.repo
            )));
        }
    }
    out.issues.sort_by_key(|i| i.number);
    for issue in &mut out.issues {
        issue.labels.sort();
        issue.labels.dedup();
    }

    let mut seen_prs = BTreeSet::new();
    for pr in &out.pulls {
        if pr.number == 0 || !seen_prs.insert(pr.number) {
            return Err(CoreError::Refused(format!(
                "invalid or duplicate pull request number {} in snapshot `{}`",
                pr.number, snap.repo
            )));
        }
    }
    out.pulls.sort_by_key(|p| p.number);
    for pr in &mut out.pulls {
        pr.labels.sort();
        pr.labels.dedup();
        pr.closes.sort_unstable();
        pr.closes.dedup();
    }

    let mut seen_ms = BTreeSet::new();
    for ms in &out.milestones {
        if ms.title.trim().is_empty() || !seen_ms.insert(ms.title.clone()) {
            return Err(CoreError::Refused(format!(
                "empty or duplicate milestone title `{}` in snapshot `{}`",
                ms.title, snap.repo
            )));
        }
    }
    out.milestones.sort_by(|a, b| a.title.cmp(&b.title));
    out.labels.sort();
    out.labels.dedup();
    out.partial.sort();
    out.partial.dedup();
    Ok(out)
}

pub fn reconcile_repo_snapshot(
    webhook_snapshot: Option<&RepoSnapshot>,
    polled_snapshot: &RepoSnapshot,
    force_stale: bool,
) -> Result<RepoReconcileOutcome, CoreError> {
    if polled_snapshot.read_at < 0 {
        return Err(CoreError::Refused(format!(
            "polled snapshot read_at must be non-negative, got {}",
            polled_snapshot.read_at
        )));
    }
    let polled_canon = canonicalize_snapshot(polled_snapshot)?;
    let candidate_edit = shared_snapshot_tree_edit(&polled_canon)?;

    let Some(ws) = webhook_snapshot else {
        let drift = SnapshotDrift {
            missing_from_webhooks: true,
            ..SnapshotDrift::default()
        };
        return Ok(RepoReconcileOutcome {
            repo: polled_canon.repo.clone(),
            status: RepoReconcileStatus::Healed,
            drift,
            snapshot: polled_canon,
            tree_edit: Some(candidate_edit),
        });
    };

    if ws.read_at < 0 {
        return Err(CoreError::Refused(format!(
            "webhook snapshot read_at must be non-negative, got {}",
            ws.read_at
        )));
    }
    let _ = shared_snapshot_tree_edit(ws)?;
    if ws.repo != polled_canon.repo {
        return Err(CoreError::Refused(format!(
            "mismatched repository slugs: webhook `{}` vs polled `{}`",
            ws.repo, polled_canon.repo
        )));
    }

    let ws_canon = canonicalize_snapshot(ws)?;
    if polled_canon.read_at < ws_canon.read_at && !force_stale {
        return Ok(RepoReconcileOutcome {
            repo: ws_canon.repo.clone(),
            status: RepoReconcileStatus::SkippedStalePoll,
            drift: SnapshotDrift::default(),
            snapshot: ws_canon,
            tree_edit: None,
        });
    }
    if !polled_canon.partial.is_empty() && ws_canon.partial.is_empty() && !force_stale {
        return Ok(RepoReconcileOutcome {
            repo: ws_canon.repo.clone(),
            status: RepoReconcileStatus::SkippedPartialPoll,
            drift: SnapshotDrift::default(),
            snapshot: ws_canon,
            tree_edit: None,
        });
    }

    let drift = SnapshotDrift {
        missing_from_webhooks: false,
        archived_changed: ws_canon.archived != polled_canon.archived,
        issues_drifted: ws_canon.issues != polled_canon.issues,
        pulls_drifted: ws_canon.pulls != polled_canon.pulls,
        milestones_drifted: ws_canon.milestones != polled_canon.milestones,
        labels_drifted: ws_canon.labels != polled_canon.labels,
        docs_drifted: ws_canon.roadmap_md != polled_canon.roadmap_md
            || ws_canon.code_map_md != polled_canon.code_map_md,
        partial_drifted: ws_canon.partial != polled_canon.partial,
    };

    if drift.has_drift() {
        Ok(RepoReconcileOutcome {
            repo: polled_canon.repo.clone(),
            status: RepoReconcileStatus::Healed,
            drift,
            snapshot: polled_canon,
            tree_edit: Some(candidate_edit),
        })
    } else {
        Ok(RepoReconcileOutcome {
            repo: polled_canon.repo.clone(),
            status: RepoReconcileStatus::InSync,
            drift,
            snapshot: polled_canon,
            tree_edit: None,
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct BackfillBatchReport {
    pub ran: bool,
    pub next_cursor: BackfillCursor,
    pub outcomes: Vec<RepoReconcileOutcome>,
    pub tree_edits: Vec<TreeEdit>,
}

pub fn run_backfill_batch(
    cursor: &BackfillCursor,
    webhook_snapshots: &BTreeMap<String, RepoSnapshot>,
    polled_snapshots: &[RepoSnapshot],
    now: UnixSeconds,
    nightly_hour_utc: u8,
    force: bool,
) -> Result<BackfillBatchReport, CoreError> {
    if now < 0 {
        return Err(CoreError::Refused("now must be non-negative".to_string()));
    }
    if nightly_hour_utc >= 24 {
        return Err(CoreError::Refused(format!(
            "nightly_hour_utc must be 0..24, got {nightly_hour_utc}"
        )));
    }

    let mut seen_repos = BTreeSet::new();
    for snap in polled_snapshots {
        if !seen_repos.insert(snap.repo.trim().to_ascii_lowercase()) {
            return Err(CoreError::Refused(format!(
                "duplicate polled repository `{}` in backfill batch",
                snap.repo
            )));
        }
    }

    let due = force || backfill_due(cursor.last_backfill_at, now, nightly_hour_utc);
    if !due {
        return Ok(BackfillBatchReport {
            ran: false,
            next_cursor: cursor.clone(),
            outcomes: Vec::new(),
            tree_edits: Vec::new(),
        });
    }

    let mut sorted_polls: Vec<&RepoSnapshot> = polled_snapshots.iter().collect();
    sorted_polls.sort_by(|a, b| a.repo.cmp(&b.repo));

    let mut outcomes = Vec::with_capacity(sorted_polls.len());
    let mut tree_edits = Vec::new();

    for polled in sorted_polls {
        let existing = webhook_snapshots.get(&polled.repo);
        let outcome = reconcile_repo_snapshot(existing, polled, force)?;
        if let Some(edit) = &outcome.tree_edit {
            tree_edits.push(edit.clone());
        }
        outcomes.push(outcome);
    }

    Ok(BackfillBatchReport {
        ran: true,
        next_cursor: BackfillCursor {
            last_backfill_at: Some(now),
        },
        outcomes,
        tree_edits,
    })
}
