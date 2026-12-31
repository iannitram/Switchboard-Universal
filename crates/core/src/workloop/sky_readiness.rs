//! Sky readiness annotation and longest-chain cost estimation (`local-only`).

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::github::Issue;
use crate::sky::chain::longest;
use crate::workloop::{
    build_catch_up_packet, evaluate_readiness, extract_code_map_snippet, propose_ghost_splits,
    PacketError, PacketInputs, ReadinessLevel, ReadinessReport, StarSpec,
};
use crate::CoreError;

const DEFAULT_PACKET_SHARE_PCT: u8 = 50;

/// Readiness annotation and UI badge metadata for a single open sky star.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkyStarReadiness {
    pub issue: u64,
    pub level: ReadinessLevel,
    pub badge_color: String,
    pub brief_bytes: usize,
    pub ghost_split_count: usize,
}

/// Pricing rates used to estimate local Qwen hours and paid cloud fallback USD.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChainPricingConfig {
    pub qwen_hours_easy: f64,
    pub qwen_hours_medium: f64,
    pub qwen_hours_hard: f64,
    pub cloud_usd_easy: f64,
    pub cloud_usd_medium: f64,
    pub cloud_usd_hard: f64,
}

impl Default for ChainPricingConfig {
    fn default() -> Self {
        Self {
            qwen_hours_easy: 0.25,
            qwen_hours_medium: 0.75,
            qwen_hours_hard: 2.0,
            cloud_usd_easy: 0.15,
            cloud_usd_medium: 0.60,
            cloud_usd_hard: 2.40,
        }
    }
}

impl ChainPricingConfig {
    fn validate(&self) -> Result<(), CoreError> {
        let fields = [
            ("qwen_hours_easy", self.qwen_hours_easy),
            ("qwen_hours_medium", self.qwen_hours_medium),
            ("qwen_hours_hard", self.qwen_hours_hard),
            ("cloud_usd_easy", self.cloud_usd_easy),
            ("cloud_usd_medium", self.cloud_usd_medium),
            ("cloud_usd_hard", self.cloud_usd_hard),
        ];
        for (name, val) in fields {
            if !val.is_finite() || val < 0.0 {
                return Err(CoreError::Refused(format!(
                    "chain pricing field '{name}' must be finite and non-negative, got {val}"
                )));
            }
        }
        Ok(())
    }

    fn qwen_hours_for(&self, size: &str) -> f64 {
        match size {
            "easy" => self.qwen_hours_easy,
            "hard" => self.qwen_hours_hard,
            _ => self.qwen_hours_medium,
        }
    }

    fn cloud_usd_for(&self, size: &str) -> f64 {
        match size {
            "easy" => self.cloud_usd_easy,
            "hard" => self.cloud_usd_hard,
            _ => self.cloud_usd_medium,
        }
    }
}

/// Estimated Qwen hours and paid cloud fallback USD for the longest blocking chain.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChainCostEstimate {
    pub chain_issues: Vec<u64>,
    pub total_qwen_hours: f64,
    pub paid_fallback_usd: f64,
    pub local_ready_stars: usize,
    pub cloud_or_split_stars: usize,
    pub missing_spec_stars: usize,
}

/// Maps a [`ReadinessLevel`] to its semantic badge color token.
#[must_use]
pub fn readiness_badge_color(level: ReadinessLevel) -> &'static str {
    match level {
        ReadinessLevel::ReadyLocal => "emerald",
        ReadinessLevel::NeedsSplit => "amber",
        ReadinessLevel::NeedsCloud => "sky",
        ReadinessLevel::MissingSpec => "slate",
    }
}

fn index_specs(specs: &[StarSpec]) -> Result<BTreeMap<u64, &StarSpec>, CoreError> {
    let mut map = BTreeMap::new();
    let mut seen = BTreeSet::new();
    for spec in specs {
        if !seen.insert(spec.issue) {
            return Err(CoreError::Refused(format!(
                "duplicate StarSpec for issue #{}",
                spec.issue
            )));
        }
        map.insert(spec.issue, spec);
    }
    Ok(map)
}

fn index_issues(issues: &[Issue]) -> Result<BTreeMap<u64, &Issue>, CoreError> {
    let mut map = BTreeMap::new();
    for issue in issues {
        if map.insert(issue.number, issue).is_some() {
            return Err(CoreError::Refused(format!(
                "duplicate Issue #{} in sky readiness input",
                issue.number
            )));
        }
    }
    Ok(map)
}

fn evaluate_with_code_map(
    spec: &StarSpec,
    code_map: &str,
    local_window_tokens: usize,
) -> ReadinessReport {
    let mut report = evaluate_readiness(spec, local_window_tokens, DEFAULT_PACKET_SHARE_PCT);
    if report.level == ReadinessLevel::ReadyLocal
        && !code_map.trim().is_empty()
        && !spec.code_map_modules.is_empty()
    {
        let snippet = extract_code_map_snippet(code_map, &spec.code_map_modules);
        if !snippet.is_empty() {
            let inputs = PacketInputs {
                star: spec,
                code_map_snippet: &snippet,
                round: 0,
                tries_left: 3,
                last_judgment: None,
                last_handoff: None,
                open_unknowns: &[],
                owner_notes: &[],
                window_tokens: local_window_tokens,
                budget_share_pct: DEFAULT_PACKET_SHARE_PCT,
            };
            if let Err(PacketError::BriefExceedsBudget { .. } | PacketError::ZeroWindow) =
                build_catch_up_packet(&inputs)
            {
                report.level = ReadinessLevel::NeedsSplit;
                report.ghost_splits = propose_ghost_splits(spec, 3);
            }
        }
    }
    report
}

fn add_checked_finite(acc: f64, delta: f64, label: &str) -> Result<f64, CoreError> {
    let next = acc + delta;
    if !next.is_finite() {
        return Err(CoreError::Refused(format!("{label} overflowed finite f64")));
    }
    Ok(next)
}

fn round_micro(value: f64) -> f64 {
    let rounded = (value * 1_000_000.0).round() / 1_000_000.0;
    if rounded == 0.0 {
        0.0
    } else {
        rounded
    }
}

fn size_from_labels(issue: &Issue) -> Option<&'static str> {
    for label in &issue.labels {
        match label.trim().to_ascii_lowercase().as_str() {
            "size:easy" => return Some("easy"),
            "size:medium" => return Some("medium"),
            "size:hard" => return Some("hard"),
            _ => {}
        }
    }
    None
}

fn normalize_size(raw: &str) -> &'static str {
    match raw.trim().to_ascii_lowercase().as_str() {
        "easy" | "s" | "small" => "easy",
        "hard" | "l" | "large" => "hard",
        _ => "medium",
    }
}

/// Annotates every open issue in `issues` with its readiness level and badge color.
///
/// Results are sorted ascending by `issue` number.
pub fn annotate_sky_readiness(
    issues: &[Issue],
    specs: &[StarSpec],
    code_map: &str,
    local_window_tokens: usize,
) -> Result<Vec<SkyStarReadiness>, CoreError> {
    if local_window_tokens == 0 {
        return Err(CoreError::Refused(
            "local_window_tokens must be greater than zero".to_string(),
        ));
    }
    let _ = index_issues(issues)?;
    let spec_map = index_specs(specs)?;
    let mut out = Vec::new();

    for issue in issues {
        if !issue.state.trim().eq_ignore_ascii_case("open") {
            continue;
        }
        let entry = match spec_map.get(&issue.number) {
            Some(spec) => {
                let report = evaluate_with_code_map(spec, code_map, local_window_tokens);
                SkyStarReadiness {
                    issue: issue.number,
                    level: report.level,
                    badge_color: readiness_badge_color(report.level).to_string(),
                    brief_bytes: report.brief_bytes,
                    ghost_split_count: report.ghost_splits.len(),
                }
            }
            None => SkyStarReadiness {
                issue: issue.number,
                level: ReadinessLevel::MissingSpec,
                badge_color: readiness_badge_color(ReadinessLevel::MissingSpec).to_string(),
                brief_bytes: 0,
                ghost_split_count: 0,
            },
        };
        out.push(entry);
    }

    out.sort_by_key(|r| r.issue);
    Ok(out)
}

/// Estimates local Qwen hours and paid cloud fallback USD for the longest blocking chain.
///
/// - `ReadyLocal` stars contribute to `total_qwen_hours` (`$0` paid fallback).
/// - `NeedsCloud` and `NeedsSplit` stars contribute to `paid_fallback_usd`.
/// - `MissingSpec` stars increment `missing_spec_stars` and reserve the medium cloud
///   fallback rate so unprepped chains do not underprice execution risk.
pub fn price_longest_chain(
    issues: &[Issue],
    specs: &[StarSpec],
    code_map: &str,
    local_window_tokens: usize,
    pricing: &ChainPricingConfig,
) -> Result<ChainCostEstimate, CoreError> {
    if local_window_tokens == 0 {
        return Err(CoreError::Refused(
            "local_window_tokens must be greater than zero".to_string(),
        ));
    }
    pricing.validate()?;
    let issue_map = index_issues(issues)?;
    let spec_map = index_specs(specs)?;
    let chain_issues = longest(issues);

    let mut total_qwen_hours = 0.0;
    let mut paid_fallback_usd = 0.0;
    let mut local_ready_stars = 0;
    let mut cloud_or_split_stars = 0;
    let mut missing_spec_stars = 0;

    for number in &chain_issues {
        let Some(issue) = issue_map.get(number) else {
            missing_spec_stars += 1;
            paid_fallback_usd = add_checked_finite(
                paid_fallback_usd,
                pricing.cloud_usd_medium,
                "paid_fallback_usd",
            )?;
            continue;
        };

        if let Some(spec) = spec_map.get(number) {
            let size = if !spec.size.trim().is_empty() {
                normalize_size(&spec.size)
            } else {
                size_from_labels(issue).unwrap_or("medium")
            };
            let report = evaluate_with_code_map(spec, code_map, local_window_tokens);
            match report.level {
                ReadinessLevel::ReadyLocal => {
                    local_ready_stars += 1;
                    total_qwen_hours = add_checked_finite(
                        total_qwen_hours,
                        pricing.qwen_hours_for(size),
                        "total_qwen_hours",
                    )?;
                }
                ReadinessLevel::NeedsCloud | ReadinessLevel::NeedsSplit => {
                    cloud_or_split_stars += 1;
                    paid_fallback_usd = add_checked_finite(
                        paid_fallback_usd,
                        pricing.cloud_usd_for(size),
                        "paid_fallback_usd",
                    )?;
                }
                ReadinessLevel::MissingSpec => {
                    missing_spec_stars += 1;
                    paid_fallback_usd = add_checked_finite(
                        paid_fallback_usd,
                        pricing.cloud_usd_medium,
                        "paid_fallback_usd",
                    )?;
                }
            }
        } else {
            missing_spec_stars += 1;
            paid_fallback_usd = add_checked_finite(
                paid_fallback_usd,
                pricing.cloud_usd_medium,
                "paid_fallback_usd",
            )?;
        }
    }

    Ok(ChainCostEstimate {
        chain_issues,
        total_qwen_hours: round_micro(total_qwen_hours),
        paid_fallback_usd: round_micro(paid_fallback_usd),
        local_ready_stars,
        cloud_or_split_stars,
        missing_spec_stars,
    })
}
