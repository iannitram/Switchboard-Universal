//! Three-valued check judge and `files_allowed` fence (`docs/work-loop.md` §1 & §6 `judge`).
//!
//! Runs every locked check in order (never short-circuiting on the first failure), enforces the
//! file fence (including locked test files even when inside an allowed glob), and truncates
//! failing output tails cleanly on UTF-8 char boundaries.

use serde::{Deserialize, Serialize};

use crate::CoreError;

use super::{LockedCheck, StarSpec};

/// Three-valued (plus explicit failure) check status (`docs/work-loop.md` §1).
/// Only `Good` satisfies `RoundJudgment::all_good()`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CheckValue {
    Good,
    Passed,
    NotGood,
    Unverified,
}

impl CheckValue {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Good => "good",
            Self::Passed => "passed",
            Self::NotGood => "not_good",
            Self::Unverified => "unverified",
        }
    }
}

/// Raw execution result returned by a caller-supplied [`CheckRunner`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckExecution {
    pub status: CheckValue,
    pub exit_code: i32,
    pub reason: String,
    pub output: String,
}

/// Trait executing locked checks without spawning processes inside `workloop/`.
pub trait CheckRunner {
    fn run_check(&self, star: &StarSpec, check: &LockedCheck) -> Result<CheckExecution, CoreError>;
}

/// Recorded outcome of a single locked check for a round.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckOutcome {
    pub name: String,
    pub status: CheckValue,
    pub exit_code: i32,
    pub reason: String,
    pub output_tail: String,
}

/// A path edited outside `files_allowed` or inside `locked_test_files`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FenceViolation {
    pub path: String,
    pub reason: String,
}

/// Complete judgment for one builder round.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoundJudgment {
    pub checks: Vec<CheckOutcome>,
    pub fence_violations: Vec<FenceViolation>,
}

impl RoundJudgment {
    /// True only when there are no fence violations, at least one check ran, and every check
    /// returned `CheckValue::Good`. `Passed`, `NotGood`, and `Unverified` never count as `Good`.
    pub fn all_good(&self) -> bool {
        self.fence_violations.is_empty()
            && !self.checks.is_empty()
            && self.checks.iter().all(|c| c.status == CheckValue::Good)
    }

    /// Every check whose status is not `CheckValue::Good`.
    pub fn not_good(&self) -> Vec<&CheckOutcome> {
        self.checks
            .iter()
            .filter(|c| c.status != CheckValue::Good)
            .collect()
    }

    /// Names of checks with status `CheckValue::Unverified`.
    /// Callers should feed these into the fixed report's "what wasn't checked" line rather than
    /// retrying unverified comparisons indefinitely.
    pub fn unverified_names(&self) -> Vec<&str> {
        self.checks
            .iter()
            .filter(|c| c.status == CheckValue::Unverified)
            .map(|c| c.name.as_str())
            .collect()
    }
}

/// Normalize path separators to `/` and strip any leading `./`.
pub fn normalize_rel_path(path: &str) -> String {
    let mut normalized = path.replace('\\', "/");
    while let Some(rest) = normalized.strip_prefix("./") {
        normalized = rest.to_string();
    }
    normalized
}

/// Truncate `text` to its last `max_bytes` bytes without splitting a UTF-8 code point.
pub fn tail_utf8(text: &str, max_bytes: usize) -> String {
    if text.len() <= max_bytes {
        return text.to_string();
    }
    let mut start = text.len() - max_bytes;
    while start < text.len() && !text.is_char_boundary(start) {
        start += 1;
    }
    text[start..].to_string()
}

/// Match a normalized relative path against a glob pattern supporting `*` within a segment,
/// `**` across segments, and `?` for a single non-`/` character.
fn glob_match(pattern: &str, path: &str) -> bool {
    let pat = pattern.as_bytes();
    let txt = path.as_bytes();
    let (pn, tn) = (pat.len(), txt.len());
    let mut dp = vec![vec![false; tn + 1]; pn + 1];
    dp[pn][tn] = true;
    for pi in (0..pn).rev() {
        if pi + 1 < pn && pat[pi] == b'*' && pat[pi + 1] == b'*' {
            let mut end = pi;
            while end < pn && pat[end] == b'*' {
                end += 1;
            }
            let after = if end < pn && pat[end] == b'/' {
                end + 1
            } else {
                end
            };
            for ti in (0..=tn).rev() {
                dp[pi][ti] = dp[after][ti] || (ti < tn && dp[pi][ti + 1]);
            }
        } else if pat[pi] == b'*' {
            for ti in (0..=tn).rev() {
                dp[pi][ti] = dp[pi + 1][ti] || (ti < tn && txt[ti] != b'/' && dp[pi][ti + 1]);
            }
        } else {
            for ti in 0..tn {
                let ch_match = pat[pi] == txt[ti] || (pat[pi] == b'?' && txt[ti] != b'/');
                dp[pi][ti] = ch_match && dp[pi + 1][ti + 1];
            }
        }
    }
    dp[0][0]
}

/// Check changed files against `locked_test_files` and `files_allowed`.
///
/// Locked test files are always flagged even if they lie inside an allowed glob pattern.
pub fn check_file_fence(
    changed_files: &[String],
    files_allowed: &[String],
    locked_test_files: &[String],
) -> Vec<FenceViolation> {
    let locked: Vec<String> = locked_test_files
        .iter()
        .map(|p| normalize_rel_path(p))
        .collect();
    let allowed: Vec<String> = files_allowed
        .iter()
        .map(|p| normalize_rel_path(p))
        .collect();

    let mut violations = Vec::new();
    for raw in changed_files {
        let path = normalize_rel_path(raw);
        if locked.iter().any(|l| l == &path) {
            violations.push(FenceViolation {
                path,
                reason: "locked test file modified".to_string(),
            });
            continue;
        }
        if !allowed.iter().any(|pat| glob_match(pat, &path)) {
            violations.push(FenceViolation {
                path,
                reason: "outside files_allowed".to_string(),
            });
        }
    }
    violations
}

/// Run every locked check in `star.checks` (never short-circuiting) and evaluate the file fence.
pub fn judge_round(
    star: &StarSpec,
    changed_files: &[String],
    runner: &dyn CheckRunner,
    tail_limit_bytes: usize,
) -> Result<RoundJudgment, CoreError> {
    let mut checks = Vec::with_capacity(star.checks.len());
    for check in &star.checks {
        let exec = runner.run_check(star, check)?;
        checks.push(CheckOutcome {
            name: check.name.clone(),
            status: exec.status,
            exit_code: exec.exit_code,
            reason: exec.reason,
            output_tail: tail_utf8(&exec.output, tail_limit_bytes),
        });
    }
    let fence_violations =
        check_file_fence(changed_files, &star.files_allowed, &star.locked_test_files);
    Ok(RoundJudgment {
        checks,
        fence_violations,
    })
}
