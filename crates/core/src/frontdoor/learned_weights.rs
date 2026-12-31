//! Configurable post-1.0 implicit-signal routing weighter (`FD-4`, `FD-9`),
//! `U11` reviewer-fix pass share computer, and `U10` bounded exploration picker.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::autopilot::review::SMALL_FIX_LOC;
use crate::frontdoor::sticky::Implicit;
use crate::joblog::{JobRow, RowSource};
use crate::CoreError;

pub const MAX_EXPLORATION_SHARE: f64 = 0.25;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ImplicitWeightPolicy {
    pub opened_in_claude: f64,
    pub re_asked: f64,
    pub abandoned: f64,
    pub copied_answer: f64,
    pub max_exploration_share: f64,
}

impl Default for ImplicitWeightPolicy {
    /// 1.0 default: implicit signals carry zero routing weight and zero exploration.
    fn default() -> Self {
        Self {
            opened_in_claude: 0.0,
            re_asked: 0.0,
            abandoned: 0.0,
            copied_answer: 0.0,
            max_exploration_share: 0.0,
        }
    }
}

impl ImplicitWeightPolicy {
    #[must_use]
    pub fn post_v1_recommended() -> Self {
        Self {
            opened_in_claude: -0.50,
            re_asked: -0.40,
            abandoned: -0.25,
            copied_answer: 0.35,
            max_exploration_share: 0.10,
        }
    }

    pub fn validate(&self) -> Result<(), CoreError> {
        for (name, val) in [
            ("opened_in_claude", self.opened_in_claude),
            ("re_asked", self.re_asked),
            ("abandoned", self.abandoned),
            ("copied_answer", self.copied_answer),
        ] {
            if !val.is_finite() || !(-1.0..=1.0).contains(&val) {
                return Err(CoreError::Refused(format!(
                    "policy weight `{name}` ({val}) must be finite and within -1.0..=1.0"
                )));
            }
        }
        if !self.max_exploration_share.is_finite()
            || !(0.0..=MAX_EXPLORATION_SHARE).contains(&self.max_exploration_share)
        {
            return Err(CoreError::Refused(format!(
                "max_exploration_share ({}) must be finite and within 0.0..={MAX_EXPLORATION_SHARE}",
                self.max_exploration_share
            )));
        }
        Ok(())
    }

    #[must_use]
    pub fn weight_for(&self, signal: Implicit) -> f64 {
        match signal {
            Implicit::OpenedInClaude => self.opened_in_claude,
            Implicit::ReAsked => self.re_asked,
            Implicit::Abandoned => self.abandoned,
            Implicit::CopiedAnswer => self.copied_answer,
        }
    }
}

#[must_use]
pub fn parse_implicit_signal(row: &JobRow) -> Option<Implicit> {
    if !row.implicit {
        return None;
    }
    if let Some(id) = row.id.as_deref() {
        if id.ends_with("#implicit-opened-in-claude") {
            return Some(Implicit::OpenedInClaude);
        }
        if id.ends_with("#implicit-re-asked") {
            return Some(Implicit::ReAsked);
        }
        if id.ends_with("#implicit-abandoned") {
            return Some(Implicit::Abandoned);
        }
        if id.ends_with("#implicit-copied-answer") {
            return Some(Implicit::CopiedAnswer);
        }
    }
    match row.outcome.as_deref() {
        Some("opened-in-claude") => Some(Implicit::OpenedInClaude),
        Some("re-asked") => Some(Implicit::ReAsked),
        Some("abandoned") => Some(Implicit::Abandoned),
        Some("copied-answer") => Some(Implicit::CopiedAnswer),
        _ => None,
    }
}

fn is_fallback_row(row: &JobRow) -> bool {
    row.fallback
        .as_deref()
        .is_some_and(|s| !s.trim().is_empty())
}

fn lane_and_model(row: &JobRow) -> Option<(&str, &str)> {
    let lane = row.lane.as_deref()?.trim();
    let model = row.model.as_deref()?.trim();
    (!lane.is_empty() && !model.is_empty()).then_some((lane, model))
}

pub fn row_routing_weight(
    row: &JobRow,
    policy: &ImplicitWeightPolicy,
) -> Result<Option<f64>, CoreError> {
    policy.validate()?;
    if is_fallback_row(row) {
        return Ok(None);
    }
    if lane_and_model(row).is_none() {
        return Ok(None);
    }
    if row.implicit {
        return Ok(parse_implicit_signal(row).map(|sig| policy.weight_for(sig)));
    }
    let is_neg = row.rating.as_deref() == Some("down")
        || row.moved == Some(true)
        || row
            .outcome
            .as_deref()
            .is_some_and(|o| o.eq_ignore_ascii_case("fail"));
    let is_pos = row.rating.as_deref() == Some("up")
        || row
            .outcome
            .as_deref()
            .is_some_and(|o| o.eq_ignore_ascii_case("pass"));
    match (is_pos, is_neg) {
        (true, true) | (false, false) => Ok(None),
        (true, false) => Ok(Some(1.0)),
        (false, true) => Ok(Some(-1.0)),
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LaneLearnedScore {
    pub lane: String,
    pub model: String,
    pub explicit_samples: usize,
    pub implicit_samples: usize,
    pub skipped_fallbacks: usize,
    pub total_weight: f64,
    pub mean_weight: f64,
}

pub fn score_lanes_with_policy(
    rows: &[JobRow],
    policy: &ImplicitWeightPolicy,
) -> Result<Vec<LaneLearnedScore>, CoreError> {
    policy.validate()?;
    let mut table: BTreeMap<(String, String), LaneLearnedScore> = BTreeMap::new();

    for row in rows {
        let Some((lane, model)) = lane_and_model(row) else {
            continue;
        };
        let key = (lane.to_string(), model.to_string());
        if is_fallback_row(row) {
            let entry = table.entry(key).or_insert_with(|| LaneLearnedScore {
                lane: lane.to_string(),
                model: model.to_string(),
                explicit_samples: 0,
                implicit_samples: 0,
                skipped_fallbacks: 0,
                total_weight: 0.0,
                mean_weight: 0.0,
            });
            entry.skipped_fallbacks = entry.skipped_fallbacks.saturating_add(1);
            continue;
        }
        let Some(weight) = row_routing_weight(row, policy)? else {
            continue;
        };
        let entry = table.entry(key).or_insert_with(|| LaneLearnedScore {
            lane: lane.to_string(),
            model: model.to_string(),
            explicit_samples: 0,
            implicit_samples: 0,
            skipped_fallbacks: 0,
            total_weight: 0.0,
            mean_weight: 0.0,
        });
        if row.implicit {
            entry.implicit_samples = entry.implicit_samples.saturating_add(1);
        } else {
            entry.explicit_samples = entry.explicit_samples.saturating_add(1);
        }
        entry.total_weight += weight;
    }

    let mut out: Vec<LaneLearnedScore> = table
        .into_values()
        .map(|mut item| {
            let denom = item.explicit_samples.saturating_add(item.implicit_samples);
            item.total_weight = (item.total_weight * 1_000_000.0).round() / 1_000_000.0;
            item.mean_weight = if denom == 0 {
                0.0
            } else {
                ((item.total_weight / denom as f64) * 1_000_000.0).round() / 1_000_000.0
            };
            item
        })
        .collect();

    out.sort_by(|a, b| {
        b.mean_weight
            .total_cmp(&a.mean_weight)
            .then_with(|| b.total_weight.total_cmp(&a.total_weight))
            .then_with(|| a.lane.cmp(&b.lane))
            .then_with(|| a.model.cmp(&b.model))
    });
    Ok(out)
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewerFixStats {
    pub clean_passes: usize,
    pub small_fix_passes: usize,
    pub large_fix_escalations: usize,
    pub hard_failures: usize,
}

impl ReviewerFixStats {
    #[must_use]
    pub fn total(&self) -> usize {
        self.clean_passes
            .saturating_add(self.small_fix_passes)
            .saturating_add(self.large_fix_escalations)
            .saturating_add(self.hard_failures)
    }

    #[must_use]
    pub fn strict_clean_share(&self) -> f64 {
        let total = self.total();
        if total == 0 {
            0.0
        } else {
            self.clean_passes as f64 / total as f64
        }
    }

    #[must_use]
    pub fn small_fix_pass_share(&self) -> f64 {
        let total = self.total();
        if total == 0 {
            0.0
        } else {
            self.clean_passes.saturating_add(self.small_fix_passes) as f64 / total as f64
        }
    }
}

#[must_use]
pub fn compute_reviewer_fix_stats(rows: &[JobRow]) -> BTreeMap<String, ReviewerFixStats> {
    let mut out: BTreeMap<String, ReviewerFixStats> = BTreeMap::new();
    let small_cap = u64::from(SMALL_FIX_LOC);

    for row in rows {
        if row.implicit || is_fallback_row(row) || row.source != RowSource::Ledger {
            continue;
        }
        let Some((lane, model)) = lane_and_model(row) else {
            continue;
        };
        let key = format!("{lane}:{model}");
        let loc = row.review_fix_loc.unwrap_or(0);
        let outcome = row.outcome.as_deref().unwrap_or("");

        if loc > small_cap {
            let stats = out.entry(key).or_default();
            stats.large_fix_escalations = stats.large_fix_escalations.saturating_add(1);
        } else if outcome.eq_ignore_ascii_case("pass") {
            let stats = out.entry(key).or_default();
            if loc == 0 {
                stats.clean_passes = stats.clean_passes.saturating_add(1);
            } else {
                stats.small_fix_passes = stats.small_fix_passes.saturating_add(1);
            }
        } else if outcome.eq_ignore_ascii_case("fail") {
            let stats = out.entry(key).or_default();
            stats.hard_failures = stats.hard_failures.saturating_add(1);
        }
    }

    out
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LaneCandidate {
    pub lane: String,
    pub model: String,
    pub score: f64,
    pub samples: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExplorationPick {
    pub lane: String,
    pub model: String,
    pub explored: bool,
    pub reason: String,
}

pub fn pick_with_bounded_exploration(
    candidates: &[LaneCandidate],
    policy: &ImplicitWeightPolicy,
    slot: u64,
) -> Result<ExplorationPick, CoreError> {
    policy.validate()?;
    if candidates.is_empty() {
        return Err(CoreError::Refused(
            "candidates must not be empty".to_string(),
        ));
    }
    let mut seen_pairs = BTreeSet::new();
    for c in candidates {
        let lane = c.lane.trim();
        let model = c.model.trim();
        if lane.is_empty() || model.is_empty() || !c.score.is_finite() {
            return Err(CoreError::Refused(
                "each candidate must have non-empty lane/model and finite score".to_string(),
            ));
        }
        if !seen_pairs.insert((lane, model)) {
            return Err(CoreError::Refused(format!(
                "duplicate candidate ({lane}, {model}) in exploration set"
            )));
        }
    }

    let mut ranked: Vec<&LaneCandidate> = candidates.iter().collect();
    ranked.sort_by(|a, b| {
        b.score
            .total_cmp(&a.score)
            .then_with(|| a.lane.cmp(&b.lane))
            .then_with(|| a.model.cmp(&b.model))
    });

    let top = ranked[0];
    let bps = (policy.max_exploration_share * 10_000.0).round() as u64;
    if bps > 0 && ranked.len() >= 2 && (slot % 10_000) < bps {
        let mut explorers: Vec<&LaneCandidate> = ranked[1..].to_vec();
        explorers.sort_by(|a, b| {
            a.samples
                .cmp(&b.samples)
                .then_with(|| b.score.total_cmp(&a.score))
                .then_with(|| a.lane.cmp(&b.lane))
                .then_with(|| a.model.cmp(&b.model))
        });
        let pick_idx = ((slot / 10_000) as usize) % explorers.len();
        let chosen = explorers[pick_idx];
        return Ok(ExplorationPick {
            lane: chosen.lane.clone(),
            model: chosen.model.clone(),
            explored: true,
            reason: format!(
                "bounded exploration slot {} ({} bps <= {:.2})",
                slot, bps, policy.max_exploration_share
            ),
        });
    }

    Ok(ExplorationPick {
        lane: top.lane.clone(),
        model: top.model.clone(),
        explored: false,
        reason: "highest learned score".to_string(),
    })
}
