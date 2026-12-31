//! Declarative gamification plugin manifest and deterministic star quest engine (Wave 54).

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::error::CoreError;
use crate::plugins::{
    PluginCommandSpec, PluginEffect, PluginManifest, PluginMcpToolSpec, PluginViewSpec,
};

/// Plugin identifier for the declarative constellation gamification plugin.
pub const GAMIFICATION_PLUGIN_ID: &str = "gamification";

/// Declarative manifest for the gamification plugin.
///
/// The MCP tool is intentionally scoped to `project-manager` so default
/// role-free MCP exposure stays strictly limited to the core tools.
#[must_use]
pub fn gamification_manifest() -> PluginManifest {
    PluginManifest {
        id: GAMIFICATION_PLUGIN_ID.to_string(),
        version: "0.1.0".to_string(),
        title: "Constellation Quests".to_string(),
        views: vec![PluginViewSpec {
            id: "quests".to_string(),
            title: "Quests".to_string(),
            entry_html: "views/quests.html".to_string(),
        }],
        commands: vec![PluginCommandSpec {
            name: "gamification-quests".to_string(),
            description: "Show constellation quest progress, streaks and badges.".to_string(),
            effects: vec![PluginEffect::Read],
            roles: Vec::new(),
        }],
        mcp_tools: vec![PluginMcpToolSpec {
            name: "gamification_quests".to_string(),
            description: "Read constellation quest progress, streaks and earned badges."
                .to_string(),
            effects: vec![PluginEffect::Read],
            roles: vec!["project-manager".to_string()],
            input_schema: json!({
                "type": "object",
                "properties": {
                    "repo": { "type": "string" }
                }
            }),
        }],
    }
}

/// Recorded closure of an issue star used to compute XP, streaks, and badges.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StarClosureEvent {
    pub repo: String,
    pub issue: u64,
    pub closed_day_utc: String,
    pub used_local_qwen: bool,
    pub first_pass_review: bool,
}

/// Achievement badge earned through deterministic quest thresholds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Badge {
    pub id: String,
    pub title: String,
    pub reason: String,
}

/// Aggregated quest progress, XP, level, streak metrics, and earned badges.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GamificationSummary {
    pub total_stars_lit: usize,
    pub local_qwen_stars: usize,
    pub first_pass_stars: usize,
    pub current_streak_days: usize,
    pub longest_streak_days: usize,
    pub level: u32,
    pub xp: u64,
    pub badges: Vec<Badge>,
}

#[derive(Debug, Clone, Copy)]
struct DedupedClosure {
    epoch_day: i64,
    used_local_qwen: bool,
    first_pass_review: bool,
}

fn is_leap_year(year: i64) -> bool {
    (year.rem_euclid(4) == 0 && year.rem_euclid(100) != 0) || year.rem_euclid(400) == 0
}

fn days_in_month(year: i64, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap_year(year) => 29,
        2 => 28,
        _ => 0,
    }
}

/// Convert a validated `YYYY-MM-DD` UTC calendar date to Unix epoch days.
fn parse_epoch_day(date: &str) -> Result<i64, CoreError> {
    let bytes = date.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return Err(CoreError::Refused(format!(
            "invalid UTC date '{date}'; expected YYYY-MM-DD"
        )));
    }
    let year_s = &date[0..4];
    let month_s = &date[5..7];
    let day_s = &date[8..10];
    if !year_s.bytes().all(|b| b.is_ascii_digit())
        || !month_s.bytes().all(|b| b.is_ascii_digit())
        || !day_s.bytes().all(|b| b.is_ascii_digit())
    {
        return Err(CoreError::Refused(format!(
            "invalid UTC date '{date}'; expected numeric YYYY-MM-DD"
        )));
    }
    let year: i64 = year_s
        .parse()
        .map_err(|_| CoreError::Refused(format!("invalid year in UTC date '{date}'")))?;
    let month: u32 = month_s
        .parse()
        .map_err(|_| CoreError::Refused(format!("invalid month in UTC date '{date}'")))?;
    let day: u32 = day_s
        .parse()
        .map_err(|_| CoreError::Refused(format!("invalid day in UTC date '{date}'")))?;

    if year <= 0 || !(1..=12).contains(&month) {
        return Err(CoreError::Refused(format!(
            "out-of-range UTC date '{date}'"
        )));
    }
    let max_day = days_in_month(year, month);
    if day < 1 || day > max_day {
        return Err(CoreError::Refused(format!(
            "out-of-range day in UTC date '{date}'"
        )));
    }

    // Howard Hinnant's civil-to-days formula (epoch 1970-01-01 = 0).
    let y = if month <= 2 { year - 1 } else { year };
    let m = i64::from(month);
    let d = i64::from(day);
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Ok(era * 146_097 + doe - 719_468)
}

/// Evaluate quest totals, XP, level, streaks, and badges deterministically from closure events.
pub fn evaluate_quests(
    events: &[StarClosureEvent],
    today_utc: &str,
) -> Result<GamificationSummary, CoreError> {
    let today_day = parse_epoch_day(today_utc)?;

    let mut deduped: BTreeMap<(String, u64), DedupedClosure> = BTreeMap::new();
    for event in events {
        let repo = event.repo.trim();
        let mut parts = repo.split('/');
        let owner = parts.next().unwrap_or("");
        let name = parts.next().unwrap_or("");
        let valid_seg = |s: &str| {
            !s.is_empty()
                && !matches!(s, "." | "..")
                && !s.starts_with('-')
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
        };
        if parts.next().is_some() || !valid_seg(owner) || !valid_seg(name) {
            return Err(CoreError::Refused(format!(
                "star closure event repo `{repo}` must be a valid `owner/name`"
            )));
        }
        if event.issue == 0 {
            return Err(CoreError::Refused(
                "star closure event issue must be greater than zero".to_string(),
            ));
        }
        let epoch_day = parse_epoch_day(&event.closed_day_utc)?;
        if epoch_day > today_day {
            return Err(CoreError::Refused(format!(
                "star closure event date '{}' cannot be after today_utc '{today_utc}'",
                event.closed_day_utc
            )));
        }
        let key = (repo.to_string(), event.issue);

        deduped
            .entry(key)
            .and_modify(|existing| {
                if epoch_day < existing.epoch_day {
                    existing.epoch_day = epoch_day;
                }
                existing.used_local_qwen |= event.used_local_qwen;
                existing.first_pass_review |= event.first_pass_review;
            })
            .or_insert(DedupedClosure {
                epoch_day,
                used_local_qwen: event.used_local_qwen,
                first_pass_review: event.first_pass_review,
            });
    }

    let total_stars_lit = deduped.len();
    let mut local_qwen_stars = 0usize;
    let mut first_pass_stars = 0usize;
    let mut unique_days = BTreeSet::new();

    for entry in deduped.values() {
        if entry.used_local_qwen {
            local_qwen_stars += 1;
        }
        if entry.first_pass_review {
            first_pass_stars += 1;
        }
        unique_days.insert(entry.epoch_day);
    }

    let xp = (total_stars_lit as u64)
        .saturating_mul(100)
        .saturating_add((local_qwen_stars as u64).saturating_mul(25))
        .saturating_add((first_pass_stars as u64).saturating_mul(50));
    let level = 1 + (xp / 500) as u32;

    let sorted_days: Vec<i64> = unique_days.into_iter().collect();
    let mut longest_streak_days = 0usize;
    let mut run = 0usize;
    let mut prev_day: Option<i64> = None;

    for &day in &sorted_days {
        if prev_day.is_some_and(|prev| day == prev + 1) {
            run += 1;
        } else {
            run = 1;
        }
        if run > longest_streak_days {
            longest_streak_days = run;
        }
        prev_day = Some(day);
    }

    let current_streak_days = match sorted_days.last().copied() {
        Some(latest) if latest == today_day || latest == today_day.saturating_sub(1) => {
            let mut streak = 1usize;
            let mut cursor = latest;
            for &day in sorted_days.iter().rev().skip(1) {
                if day == cursor - 1 {
                    streak += 1;
                    cursor = day;
                } else {
                    break;
                }
            }
            streak
        }
        _ => 0,
    };

    let mut badges = Vec::new();
    if total_stars_lit >= 1 {
        badges.push(Badge {
            id: "first-light".to_string(),
            title: "First Light".to_string(),
            reason: "Lit at least 1 star.".to_string(),
        });
    }
    if local_qwen_stars >= 5 {
        badges.push(Badge {
            id: "local-artisan".to_string(),
            title: "Local Artisan".to_string(),
            reason: "Lit at least 5 stars using local Qwen.".to_string(),
        });
    }
    if first_pass_stars >= 3 {
        badges.push(Badge {
            id: "clean-orbit".to_string(),
            title: "Clean Orbit".to_string(),
            reason: "Lit at least 3 stars with first-pass review.".to_string(),
        });
    }
    if longest_streak_days >= 3 {
        badges.push(Badge {
            id: "constellation-streak".to_string(),
            title: "Constellation Streak".to_string(),
            reason: "Maintained at least a 3-day closure streak.".to_string(),
        });
    }

    Ok(GamificationSummary {
        total_stars_lit,
        local_qwen_stars,
        first_pass_stars,
        current_streak_days,
        longest_streak_days,
        level,
        xp,
        badges,
    })
}
