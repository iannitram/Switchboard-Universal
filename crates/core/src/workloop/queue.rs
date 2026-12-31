//! Prefix-ordered local Qwen queue and overnight shift scheduling (`local-only`).

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::error::CoreError;

use super::readiness::{evaluate_readiness, ReadinessLevel};
use super::StarSpec;

/// Local wall-clock hour window `[start_hour_local, end_hour_local)` for
/// overnight local-model execution.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct OvernightShiftWindow {
    pub start_hour_local: u8,
    pub end_hour_local: u8,
}

impl Default for OvernightShiftWindow {
    fn default() -> Self {
        Self {
            start_hour_local: 22,
            end_hour_local: 7,
        }
    }
}

impl OvernightShiftWindow {
    /// Creates a validated overnight shift window. Rejects hours `>= 24`.
    pub fn new(start_hour_local: u8, end_hour_local: u8) -> Result<Self, CoreError> {
        if start_hour_local >= 24 {
            return Err(CoreError::Parse(format!(
                "invalid shift start hour {start_hour_local}: expected 0..=23"
            )));
        }
        if end_hour_local >= 24 {
            return Err(CoreError::Parse(format!(
                "invalid shift end hour {end_hour_local}: expected 0..=23"
            )));
        }
        Ok(Self {
            start_hour_local,
            end_hour_local,
        })
    }

    /// Returns whether `hour_local` (`0..=23`) falls inside this shift window.
    ///
    /// When `start_hour_local == end_hour_local`, the window covers all 24 hours.
    /// When `start_hour_local > end_hour_local`, the window crosses midnight.
    pub fn is_active(&self, hour_local: u8) -> bool {
        if hour_local >= 24 {
            return false;
        }
        if self.start_hour_local == self.end_hour_local {
            true
        } else if self.start_hour_local < self.end_hour_local {
            (self.start_hour_local..self.end_hour_local).contains(&hour_local)
        } else {
            hour_local >= self.start_hour_local || hour_local < self.end_hour_local
        }
    }
}

fn dir_prefix(path: &str) -> &str {
    let trimmed = path.trim().trim_start_matches("./");
    match trimmed.rfind('/') {
        Some(idx) if idx > 0 => &trimmed[..idx],
        _ => "",
    }
}

/// Builds a deterministic prompt-prefix affinity key for KV-cache reuse:
/// normalized `star.repo`, sorted `star.code_map_modules` joined by `,`, and
/// the first directory prefix of `star.files_allowed`, separated by `|`.
pub fn star_prefix_key(star: &StarSpec) -> String {
    let repo = star.repo.trim().to_ascii_lowercase();
    let mut modules: Vec<String> = star
        .code_map_modules
        .iter()
        .map(|m| m.trim().to_string())
        .filter(|m| !m.is_empty())
        .collect();
    modules.sort();
    modules.dedup();
    let first_dir = star
        .files_allowed
        .iter()
        .map(|p| dir_prefix(p))
        .find(|p| !p.is_empty())
        .unwrap_or("");
    format!("{repo}|{}|{first_dir}", modules.join(","))
}

/// Returns the byte length of the longest common UTF-8 char-boundary prefix
/// between `a` and `b`.
pub fn shared_prefix_bytes(a: &str, b: &str) -> usize {
    let mut shared = 0usize;
    for (ca, cb) in a.chars().zip(b.chars()) {
        if ca == cb {
            shared += ca.len_utf8();
        } else {
            break;
        }
    }
    shared
}

/// Reorders `stars` to maximize consecutive prompt-prefix overlap for local
/// KV-cache reuse.
///
/// The first (highest-priority) star is preserved as anchor 0. Each subsequent
/// slot greedily selects the remaining star whose [`star_prefix_key`] shares
/// the longest common prefix with the previous star's key, breaking ties by
/// original index so priority order is preserved.
pub fn order_by_prefix(stars: &[StarSpec]) -> Vec<StarSpec> {
    if stars.len() <= 1 {
        return stars.to_vec();
    }
    let keys: Vec<String> = stars.iter().map(star_prefix_key).collect();
    let mut used = vec![false; stars.len()];
    let mut ordered = Vec::with_capacity(stars.len());

    used[0] = true;
    let mut prev_idx = 0usize;
    ordered.push(stars[0].clone());

    for _ in 1..stars.len() {
        let prev_key = &keys[prev_idx];
        let mut best: Option<(usize, usize)> = None;
        for (idx, key) in keys.iter().enumerate() {
            if used[idx] {
                continue;
            }
            let score = shared_prefix_bytes(prev_key, key);
            match best {
                None => best = Some((score, idx)),
                Some((best_score, _)) if score > best_score => best = Some((score, idx)),
                _ => {}
            }
        }
        if let Some((_, next_idx)) = best {
            used[next_idx] = true;
            prev_idx = next_idx;
            ordered.push(stars[next_idx].clone());
        }
    }

    ordered
}

/// Resulting schedule for an overnight local shift evaluation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShiftSchedule {
    pub active: bool,
    pub queued: Vec<StarSpec>,
    pub deferred_non_local: Vec<(String, ReadinessLevel)>,
}

/// Evaluates ready stars for overnight local execution, enforcing readiness
/// filtering, shift-window gating, one star per repo, and prefix ordering.
pub fn plan_overnight_shift(
    ready_stars: &[StarSpec],
    window: OvernightShiftWindow,
    current_hour_local: u8,
    local_window_tokens: usize,
    packet_share_pct: u8,
) -> ShiftSchedule {
    let mut local_candidates = Vec::new();
    let mut deferred_non_local = Vec::new();

    for star in ready_stars {
        let report = evaluate_readiness(star, local_window_tokens, packet_share_pct);
        if report.level == ReadinessLevel::ReadyLocal {
            local_candidates.push(star.clone());
        } else {
            deferred_non_local.push((star.star_id(), report.level));
        }
    }

    if !window.is_active(current_hour_local) {
        return ShiftSchedule {
            active: false,
            queued: Vec::new(),
            deferred_non_local,
        };
    }

    let mut seen_repos = BTreeSet::new();
    let mut per_repo = Vec::new();
    for star in local_candidates {
        if seen_repos.insert(star.repo.trim().to_ascii_lowercase()) {
            per_repo.push(star);
        }
    }

    let queued = order_by_prefix(&per_repo);
    ShiftSchedule {
        active: true,
        queued,
        deferred_non_local,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_prefix_respects_utf8_boundaries() {
        let a = "repo|αβγ|crates/a";
        let b = "repo|αβδ|crates/a";
        let shared = shared_prefix_bytes(a, b);
        assert!(a.is_char_boundary(shared));
        assert_eq!(&a[..shared], "repo|αβ");
    }

    #[test]
    fn dir_prefix_strips_filename_and_dot_slash() {
        assert_eq!(
            dir_prefix("./crates/core/src/workloop/queue.rs"),
            "crates/core/src/workloop"
        );
        assert_eq!(dir_prefix("Cargo.toml"), "");
        assert_eq!(dir_prefix("./README.md"), "");
    }
}
