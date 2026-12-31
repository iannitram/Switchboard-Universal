use std::collections::BTreeSet;

use serde_json::Value;

use crate::clock::UnixSeconds;
use crate::github::webhooks::shared_snapshot_tree_edit;
use crate::github::{Issue, PullRequest, RepoSnapshot};
use crate::unit::lease::TreeEdit;
use crate::CoreError;

/// Result of applying a single GitHub webhook payload to a [`RepoSnapshot`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WebhookApplyOutcome {
    pub changed: bool,
    pub event: String,
    pub summary: String,
    pub tree_edit: Option<TreeEdit>,
}

/// Incrementally applies a GitHub webhook event payload to `snapshot`.
///
/// Validates that `snapshot.repo` is a well-formed `owner/name` slug and that
/// `payload["repository"]["full_name"]` matches `snapshot.repo` so cross-repo
/// payloads can never corrupt another repository's snapshot.
///
/// # Errors
/// Returns [`CoreError::Refused`] on invalid/mismatched repository slugs, or
/// [`CoreError::Parse`] on malformed event payloads.
pub fn apply_webhook_payload(
    snapshot: &mut RepoSnapshot,
    event: &str,
    payload: &Value,
    received_at: UnixSeconds,
) -> Result<WebhookApplyOutcome, CoreError> {
    validate_repo_slug(&snapshot.repo)?;

    let payload_repo = payload
        .get("repository")
        .and_then(|r| r.get("full_name"))
        .and_then(Value::as_str)
        .ok_or_else(|| {
            CoreError::Refused("webhook payload missing repository.full_name".to_string())
        })?;
    if payload_repo != snapshot.repo {
        return Err(CoreError::Refused(format!(
            "webhook repository.full_name {payload_repo:?} does not match snapshot repo {:?}",
            snapshot.repo
        )));
    }

    let (changed, summary) = match event {
        "issues" => apply_issue_event(snapshot, payload)?,
        "pull_request" => apply_pull_request_event(snapshot, payload)?,
        "check_suite" => apply_check_suite_event(snapshot, payload)?,
        "repository" => apply_repository_event(snapshot, payload),
        _ => (false, "ignored event".to_string()),
    };

    let tree_edit = if changed {
        snapshot.read_at = snapshot.read_at.max(received_at);
        Some(shared_snapshot_tree_edit(snapshot)?)
    } else {
        None
    };

    Ok(WebhookApplyOutcome {
        changed,
        event: event.to_string(),
        summary,
        tree_edit,
    })
}

fn validate_repo_slug(repo: &str) -> Result<(), CoreError> {
    if repo != repo.trim() {
        return Err(CoreError::Refused(format!(
            "invalid repository slug {repo:?}; leading or trailing whitespace"
        )));
    }
    let mut parts = repo.split('/');
    let owner = parts.next().unwrap_or("");
    let name = parts.next().unwrap_or("");
    let bad_seg = |s: &str| s.is_empty() || s == "." || s == "..";
    if bad_seg(owner)
        || bad_seg(name)
        || parts.next().is_some()
        || repo.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return Err(CoreError::Refused(format!(
            "invalid repository slug {repo:?}; expected owner/name"
        )));
    }
    Ok(())
}

fn apply_issue_event(
    snapshot: &mut RepoSnapshot,
    payload: &Value,
) -> Result<(bool, String), CoreError> {
    let issue_val = payload
        .get("issue")
        .ok_or_else(|| CoreError::Parse("issues webhook missing 'issue' object".to_string()))?;
    let number = issue_val
        .get("number")
        .and_then(Value::as_u64)
        .filter(|&n| n >= 1)
        .ok_or_else(|| CoreError::Parse("issues webhook missing valid issue.number".to_string()))?;
    let title = issue_val
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let state = issue_val
        .get("state")
        .and_then(Value::as_str)
        .unwrap_or("open")
        .to_ascii_lowercase();
    let labels = extract_labels(issue_val.get("labels"));
    let milestone = issue_val
        .get("milestone")
        .and_then(|m| m.get("title"))
        .and_then(Value::as_str)
        .map(str::to_string);
    let body = issue_val
        .get("body")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();

    let closed_by_pr = snapshot
        .issues
        .iter()
        .find(|i| i.number == number)
        .and_then(|i| i.closed_by_pr);

    let updated = Issue {
        number,
        title,
        state,
        labels,
        milestone,
        body,
        closed_by_pr,
    };

    if let Some(existing) = snapshot.issues.iter_mut().find(|i| i.number == number) {
        if *existing == updated {
            return Ok((false, format!("issue #{number} unchanged")));
        }
        *existing = updated;
        Ok((true, format!("updated issue #{number}")))
    } else {
        snapshot.issues.push(updated);
        snapshot.issues.sort_by_key(|i| i.number);
        Ok((true, format!("inserted issue #{number}")))
    }
}

fn apply_pull_request_event(
    snapshot: &mut RepoSnapshot,
    payload: &Value,
) -> Result<(bool, String), CoreError> {
    let pr_val = payload.get("pull_request").ok_or_else(|| {
        CoreError::Parse("pull_request webhook missing 'pull_request' object".to_string())
    })?;
    let number = pr_val
        .get("number")
        .and_then(Value::as_u64)
        .filter(|&n| n >= 1)
        .ok_or_else(|| {
            CoreError::Parse("pull_request webhook missing valid pull_request.number".to_string())
        })?;
    let title = pr_val
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let merged = pr_val
        .get("merged")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let state = if merged {
        "merged".to_string()
    } else {
        pr_val
            .get("state")
            .and_then(Value::as_str)
            .unwrap_or("open")
            .to_ascii_lowercase()
    };
    let head_sha = pr_val
        .get("head")
        .and_then(|h| h.get("sha"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let head_ref = pr_val
        .get("head")
        .and_then(|h| h.get("ref"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let draft = pr_val
        .get("draft")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let labels = extract_labels(pr_val.get("labels"));
    let body = pr_val.get("body").and_then(Value::as_str).unwrap_or("");
    let closes = extract_closes(body);

    if let Some(existing) = snapshot.pulls.iter_mut().find(|p| p.number == number) {
        let head_changed = !head_sha.is_empty() && head_sha != existing.head_sha;
        let ci_on_head = if head_changed && state != "merged" && state != "closed" {
            "pending".to_string()
        } else {
            existing.ci_on_head.clone()
        };
        let verdicts = existing.verdicts.clone();
        let updated = PullRequest {
            number,
            title,
            state,
            head_sha,
            head_ref,
            labels,
            closes,
            verdicts,
            ci_on_head,
            draft,
        };
        let pr_changed = *existing != updated;
        *existing = updated;
        let issues_closed = if merged {
            close_linked_issues(
                snapshot,
                &existing_closes_copy(&snapshot.pulls, number),
                number,
            )
        } else {
            false
        };
        if !pr_changed && !issues_closed {
            return Ok((false, format!("pull request #{number} unchanged")));
        }
        Ok((true, format!("updated pull request #{number}")))
    } else {
        let closes_for_merge = closes.clone();
        let inserted = PullRequest {
            number,
            title,
            state,
            head_sha,
            head_ref,
            labels,
            closes,
            verdicts: Vec::new(),
            ci_on_head: "pending".to_string(),
            draft,
        };
        snapshot.pulls.push(inserted);
        snapshot.pulls.sort_by_key(|p| p.number);
        if merged {
            let _ = close_linked_issues(snapshot, &closes_for_merge, number);
        }
        Ok((true, format!("inserted pull request #{number}")))
    }
}

fn existing_closes_copy(pulls: &[PullRequest], number: u64) -> Vec<u64> {
    pulls
        .iter()
        .find(|p| p.number == number)
        .map(|p| p.closes.clone())
        .unwrap_or_default()
}

fn close_linked_issues(snapshot: &mut RepoSnapshot, closes: &[u64], pr_number: u64) -> bool {
    let mut changed = false;
    for issue in &mut snapshot.issues {
        if closes.contains(&issue.number)
            && (issue.state != "closed" || issue.closed_by_pr != Some(pr_number))
        {
            issue.state = "closed".to_string();
            issue.closed_by_pr = Some(pr_number);
            changed = true;
        }
    }
    changed
}

fn apply_check_suite_event(
    snapshot: &mut RepoSnapshot,
    payload: &Value,
) -> Result<(bool, String), CoreError> {
    let suite = payload.get("check_suite").ok_or_else(|| {
        CoreError::Parse("check_suite webhook missing 'check_suite' object".to_string())
    })?;
    let head_sha = suite
        .get("head_sha")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            CoreError::Parse(
                "check_suite webhook missing non-empty check_suite.head_sha".to_string(),
            )
        })?;
    let status = suite
        .get("status")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_ascii_lowercase();
    let conclusion = suite
        .get("conclusion")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_ascii_lowercase();

    let mapped_ci = if status != "completed" {
        "pending"
    } else {
        match conclusion.as_str() {
            "success" | "neutral" | "skipped" => "success",
            "failure" | "timed_out" | "cancelled" | "action_required" | "startup_failure" => {
                "failure"
            }
            _ => "pending",
        }
    };

    let mut updated_count = 0usize;
    for pr in &mut snapshot.pulls {
        if pr.head_sha == head_sha && pr.ci_on_head != mapped_ci {
            pr.ci_on_head = mapped_ci.to_string();
            updated_count += 1;
        }
    }

    if updated_count > 0 {
        Ok((
            true,
            format!("updated check_suite ci_on_head={mapped_ci} for {updated_count} PR(s)"),
        ))
    } else {
        Ok((false, format!("check_suite unchanged for sha {head_sha}")))
    }
}

fn apply_repository_event(snapshot: &mut RepoSnapshot, payload: &Value) -> (bool, String) {
    let next_archived = payload
        .get("repository")
        .and_then(|r| r.get("archived"))
        .and_then(Value::as_bool)
        .or_else(|| match payload.get("action").and_then(Value::as_str) {
            Some("archived") => Some(true),
            Some("unarchived") => Some(false),
            _ => None,
        });

    match next_archived {
        Some(archived) if archived != snapshot.archived => {
            snapshot.archived = archived;
            (true, format!("repository archived={archived}"))
        }
        _ => (false, "repository state unchanged".to_string()),
    }
}

fn extract_labels(value: Option<&Value>) -> Vec<String> {
    let Some(arr) = value.and_then(Value::as_array) else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|item| {
            item.as_str()
                .or_else(|| item.get("name").and_then(Value::as_str))
                .map(str::to_string)
        })
        .collect()
}

fn extract_closes(body: &str) -> Vec<u64> {
    const KEYWORDS: &[&str] = &[
        "closes", "closed", "close", "fixes", "fixed", "fix", "resolves", "resolved", "resolve",
    ];
    let mut found = BTreeSet::new();
    let lower = body.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    for kw in KEYWORDS {
        let kw_bytes = kw.as_bytes();
        let mut i = 0;
        while i + kw_bytes.len() < bytes.len() {
            if bytes[i..].starts_with(kw_bytes) {
                let left_ok = i == 0 || !bytes[i - 1].is_ascii_alphanumeric();
                let mut pos = i + kw_bytes.len();
                let right_boundary =
                    pos < bytes.len() && (bytes[pos] == b':' || bytes[pos].is_ascii_whitespace());
                if left_ok && right_boundary {
                    if bytes[pos] == b':' {
                        pos += 1;
                    }
                    while pos < bytes.len() && bytes[pos].is_ascii_whitespace() {
                        pos += 1;
                    }
                    if pos < bytes.len() && bytes[pos] == b'#' {
                        pos += 1;
                        let start = pos;
                        while pos < bytes.len() && bytes[pos].is_ascii_digit() {
                            pos += 1;
                        }
                        if pos > start {
                            if let Ok(num) = lower[start..pos].parse::<u64>() {
                                if num >= 1 {
                                    found.insert(num);
                                }
                            }
                        }
                    }
                }
                i += kw_bytes.len();
            } else {
                i += 1;
            }
        }
    }
    found.into_iter().collect()
}
