//! Pure-Rust [`RepoSnapshot`] and [`JobRow`] star-closure projector feeding
//! the Constellation Quests engine (`feature: gamification`).

use std::collections::BTreeMap;

use crate::clock::UnixSeconds;
use crate::gamification::{evaluate_quests, GamificationSummary, StarClosureEvent};
use crate::github::snapshot::{PullRequest, RepoSnapshot};
use crate::joblog::JobRow;
use crate::CoreError;

const SECONDS_PER_DAY: i64 = 86_400;
const MAX_SUPPORTED_EPOCH_SECONDS: i64 = 253_402_300_799; // 9999-12-31T23:59:59Z

/// Converts Unix epoch seconds (`0..=253_402_300_799`) into a UTC calendar date `"YYYY-MM-DD"`.
pub fn epoch_seconds_to_utc_day(ts: UnixSeconds) -> Result<String, CoreError> {
    if !(0..=MAX_SUPPORTED_EPOCH_SECONDS).contains(&ts) {
        return Err(CoreError::Refused(format!(
            "unix timestamp {ts} outside supported 1970-01-01..=9999-12-31 UTC range"
        )));
    }

    let days = ts.div_euclid(SECONDS_PER_DAY);
    let z = days + 719_468;
    let era = z / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };

    if !(0..=9999).contains(&year) {
        return Err(CoreError::Refused(format!(
            "unix timestamp {ts} maps outside supported UTC year range 0000..=9999: {year}"
        )));
    }

    Ok(format!("{year:04}-{m:02}-{d:02}"))
}

pub fn validate_repo_slug(repo: &str) -> Result<(), CoreError> {
    let mut parts = repo.split('/');
    let Some(owner) = parts.next() else {
        return Err(CoreError::Refused(format!("invalid repo slug: {repo:?}")));
    };
    let Some(name) = parts.next() else {
        return Err(CoreError::Refused(format!(
            "repo slug must be owner/name: {repo:?}"
        )));
    };
    if parts.next().is_some()
        || owner.is_empty()
        || name.is_empty()
        || owner == "."
        || name == "."
        || repo.contains('\\')
        || repo.contains("..")
        || repo.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return Err(CoreError::Refused(format!(
            "repo slug must be strict owner/name without traversal or control chars: {repo:?}"
        )));
    }
    Ok(())
}

pub fn project_snapshot_closures(
    snapshots: &[RepoSnapshot],
    rows: &[JobRow],
    closed_at_overrides: &BTreeMap<(String, u64), UnixSeconds>,
) -> Result<Vec<StarClosureEvent>, CoreError> {
    for ((repo, issue), &ts) in closed_at_overrides {
        validate_repo_slug(repo)?;
        if *issue == 0 || !(0..=MAX_SUPPORTED_EPOCH_SECONDS).contains(&ts) {
            return Err(CoreError::Refused(format!(
                "invalid closed_at override for {repo}#{issue}: {ts}"
            )));
        }
    }

    let mut projected: BTreeMap<(String, u64), StarClosureEvent> = BTreeMap::new();

    for snap in snapshots {
        validate_repo_slug(&snap.repo)?;
        if snap.read_at < 0 {
            return Err(CoreError::Refused(format!(
                "negative snapshot read_at for {}: {}",
                snap.repo, snap.read_at
            )));
        }

        let merged_prs: Vec<&PullRequest> = snap
            .pulls
            .iter()
            .filter(|pr| pr.state.eq_ignore_ascii_case("merged"))
            .collect();

        for issue in &snap.issues {
            if issue.number == 0 || !issue.state.eq_ignore_ascii_case("closed") {
                continue;
            }

            let closing_pr = find_closing_merged_pr(issue.number, issue.closed_by_pr, &merged_prs);
            let Some(pr) = closing_pr else {
                continue;
            };

            let key = (snap.repo.clone(), issue.number);
            let ts = closed_at_overrides
                .get(&key)
                .copied()
                .unwrap_or(snap.read_at);
            let closed_day_utc = epoch_seconds_to_utc_day(ts)?;

            let matching_rows: Vec<&JobRow> = rows
                .iter()
                .filter(|row| row_matches_star(row, &snap.repo, issue.number, pr.number))
                .collect();

            let used_local_qwen = matching_rows.iter().any(|row| is_successful_qwen_row(row));

            let verdicts_clean = !pr.verdicts.is_empty()
                && pr.verdicts.iter().all(|v| v.verdict == "PASS")
                && !pr.labels.iter().any(|l| l == "fixed-in-review");

            let rows_clean = !matching_rows.iter().any(|row| {
                row.rounds.is_some_and(|r| r > 1)
                    || row.review_fix_loc.is_some_and(|loc| loc > 0)
                    || row.outcome.as_deref().is_some_and(is_negative_outcome)
            });

            let first_pass_review = verdicts_clean && rows_clean;

            projected
                .entry(key)
                .and_modify(|existing| {
                    if closed_day_utc < existing.closed_day_utc {
                        existing.closed_day_utc = closed_day_utc.clone();
                    }
                    existing.used_local_qwen |= used_local_qwen;
                    existing.first_pass_review |= first_pass_review;
                })
                .or_insert(StarClosureEvent {
                    repo: snap.repo.clone(),
                    issue: issue.number,
                    closed_day_utc,
                    used_local_qwen,
                    first_pass_review,
                });
        }
    }

    Ok(projected.into_values().collect())
}

pub fn evaluate_projected_quests(
    snapshots: &[RepoSnapshot],
    rows: &[JobRow],
    closed_at_overrides: &BTreeMap<(String, u64), UnixSeconds>,
    today_utc: &str,
) -> Result<GamificationSummary, CoreError> {
    let events = project_snapshot_closures(snapshots, rows, closed_at_overrides)?;
    evaluate_quests(&events, today_utc)
}

fn find_closing_merged_pr<'a>(
    issue_number: u64,
    closed_by_pr: Option<u64>,
    merged_prs: &[&'a PullRequest],
) -> Option<&'a PullRequest> {
    if let Some(pr_num) = closed_by_pr {
        if let Some(pr) = merged_prs.iter().find(|pr| pr.number == pr_num) {
            return Some(*pr);
        }
    }
    merged_prs
        .iter()
        .filter(|pr| pr.closes.contains(&issue_number))
        .min_by_key(|pr| pr.number)
        .copied()
}

fn id_matches_num(id: &str, repo: &str, num: u64) -> bool {
    let prefix = format!("{repo}#{num}");
    id == prefix
        || id
            .strip_prefix(&prefix)
            .is_some_and(|rest| rest.starts_with(':') || rest.starts_with('/'))
}

fn row_matches_star(row: &JobRow, repo: &str, issue_number: u64, pr_number: u64) -> bool {
    let Some(id) = row.id.as_deref() else {
        return false;
    };
    id_matches_num(id, repo, issue_number) || id_matches_num(id, repo, pr_number)
}

fn is_positive_outcome(outcome: Option<&str>) -> bool {
    outcome.is_some_and(|o| {
        matches!(
            o.trim().to_ascii_lowercase().as_str(),
            "pass" | "passed" | "ok" | "done" | "merged"
        )
    })
}

fn is_negative_outcome(outcome: &str) -> bool {
    matches!(
        outcome.trim().to_ascii_lowercase().as_str(),
        "fail" | "failed" | "error" | "timeout" | "refused" | "aborted"
    )
}

fn is_successful_qwen_row(row: &JobRow) -> bool {
    if row.implicit
        || row
            .fallback
            .as_deref()
            .is_some_and(|s| !s.trim().is_empty())
    {
        return false;
    }
    if !is_positive_outcome(row.outcome.as_deref()) {
        return false;
    }
    let lane_is_qwen = row
        .lane
        .as_deref()
        .is_some_and(|lane| lane.eq_ignore_ascii_case("qwen"));
    let model_is_qwen = row
        .model
        .as_deref()
        .is_some_and(|model| model.to_ascii_lowercase().contains("qwen"));
    lane_is_qwen || model_is_qwen
}
