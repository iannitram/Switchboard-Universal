//! Dependency-ordered ready star selection for the work loop (`docs/work-loop.md` §6 `backlog`).
//!
//! Uses `crate::sky::chain::edges` plus optional explicit `(blocked, blocker)` links to find open
//! blockers, validates readiness (brief, locked checks, `files_allowed`), enforces at most one
//! active star at a time per repository, and ranks ready stars deterministically by how many
//! downstream open stars they unblock (descending), then `(repo, issue)` ascending.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use serde::{Deserialize, Serialize};

use crate::github::Issue;
use crate::sky::chain;

use super::StarSpec;

/// Reasons a star is not yet ready to enter the work loop.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReadinessGap {
    MissingBrief,
    NoLockedChecks,
    NoFilesAllowed,
}

/// Result of planning the current backlog.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BacklogPlan {
    /// Ready stars ordered by downstream unblock count descending, then `(repo, issue)` ascending.
    pub ready: Vec<StarSpec>,
    /// Stars blocked by at least one open issue: `(star_id, open_blocker_numbers)`.
    pub blocked: Vec<(String, Vec<u64>)>,
    /// Stars failing readiness checks: `(star_id, gaps)`.
    pub not_ready: Vec<(String, Vec<ReadinessGap>)>,
    /// Stars waiting because their repository already has an active star: `(repo, star_id)`.
    pub busy_repos: Vec<(String, String)>,
}

/// Check a star for missing prerequisites required before building.
pub fn readiness_gaps(star: &StarSpec) -> Vec<ReadinessGap> {
    let mut gaps = Vec::new();
    if star.brief.trim().is_empty() {
        gaps.push(ReadinessGap::MissingBrief);
    }
    if star.checks.is_empty() {
        gaps.push(ReadinessGap::NoLockedChecks);
    }
    if star.files_allowed.is_empty() {
        gaps.push(ReadinessGap::NoFilesAllowed);
    }
    gaps
}

/// Count how many distinct open issues transitively depend on `root` via `blocker -> blocked`.
fn downstream_count(root: u64, arrows: &BTreeMap<u64, BTreeSet<u64>>) -> usize {
    let mut visited = BTreeSet::new();
    let mut queue = VecDeque::new();
    if let Some(next) = arrows.get(&root) {
        for &n in next {
            if visited.insert(n) {
                queue.push_back(n);
            }
        }
    }
    while let Some(node) = queue.pop_front() {
        if let Some(next) = arrows.get(&node) {
            for &n in next {
                if visited.insert(n) {
                    queue.push_back(n);
                }
            }
        }
    }
    visited.len()
}

/// Plan the backlog into `ready`, `blocked`, `not_ready`, and `busy_repos`.
pub fn plan_backlog(
    stars: &[StarSpec],
    issues: &[Issue],
    extra_edges: &[(u64, u64)],
    active_repos: &BTreeSet<String>,
) -> BacklogPlan {
    let open_issues: BTreeSet<u64> = issues
        .iter()
        .filter(|i| i.state == "open")
        .map(|i| i.number)
        .collect();

    let mut blockers_of: BTreeMap<u64, BTreeSet<u64>> = BTreeMap::new();
    let mut arrows: BTreeMap<u64, BTreeSet<u64>> = BTreeMap::new();

    for (blocked, blocker) in chain::edges(issues)
        .into_iter()
        .chain(extra_edges.iter().copied())
    {
        if blocked == blocker {
            continue;
        }
        if open_issues.contains(&blocker) {
            blockers_of.entry(blocked).or_default().insert(blocker);
            if open_issues.contains(&blocked) {
                arrows.entry(blocker).or_default().insert(blocked);
            }
        }
    }

    let mut ready_scored: Vec<(usize, StarSpec)> = Vec::new();
    let mut blocked = Vec::new();
    let mut not_ready = Vec::new();
    let mut busy_repos = Vec::new();

    for star in stars {
        let gaps = readiness_gaps(star);
        if !gaps.is_empty() {
            not_ready.push((star.star_id(), gaps));
            continue;
        }
        if let Some(open_blockers) = blockers_of.get(&star.issue) {
            if !open_blockers.is_empty() {
                let list: Vec<u64> = open_blockers.iter().copied().collect();
                blocked.push((star.star_id(), list));
                continue;
            }
        }
        if active_repos.contains(&star.repo) {
            busy_repos.push((star.repo.clone(), star.star_id()));
            continue;
        }
        let score = downstream_count(star.issue, &arrows);
        ready_scored.push((score, star.clone()));
    }

    ready_scored.sort_by(|(sa, a), (sb, b)| {
        sb.cmp(sa)
            .then_with(|| a.repo.cmp(&b.repo))
            .then_with(|| a.issue.cmp(&b.issue))
    });

    BacklogPlan {
        ready: ready_scored.into_iter().map(|(_, s)| s).collect(),
        blocked,
        not_ready,
        busy_repos,
    }
}

/// Return at most one ready star per repository, preserving the priority order of `plan.ready`.
pub fn next_per_repo(plan: &BacklogPlan) -> Vec<StarSpec> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for star in &plan.ready {
        if seen.insert(star.repo.as_str()) {
            out.push(star.clone());
        }
    }
    out
}
