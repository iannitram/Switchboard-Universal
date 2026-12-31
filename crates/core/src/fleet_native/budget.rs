//! Native pool budget pace evaluator (Wave 49, `fleet-rust-budget-pace`).

use crate::clock::UnixSeconds;
use crate::CoreError;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Exit code returned when spending must brake (`AUTO-1`).
pub const BUDGET_BRAKE_EXIT_CODE: i32 = 75;

fn default_stale_limit_min() -> i64 {
    120
}

fn round2(value: f64) -> f64 {
    let scaled = value * 100.0;
    if !scaled.is_finite() {
        return value;
    }
    let rounded = scaled.round() / 100.0;
    if rounded == 0.0 {
        0.0
    } else {
        rounded
    }
}

fn validate_non_empty(label: &str, value: &str) -> Result<(), CoreError> {
    if value.trim().is_empty() {
        return Err(CoreError::Refused(format!("{label} must be non-empty")));
    }
    if value.chars().any(char::is_control) {
        return Err(CoreError::Refused(format!(
            "{label} must not contain control characters"
        )));
    }
    Ok(())
}

fn validate_non_negative_finite(label: &str, value: f64) -> Result<(), CoreError> {
    if !value.is_finite() || value < 0.0 {
        return Err(CoreError::Refused(format!(
            "{label} must be a finite non-negative number"
        )));
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PoolWindowConfig {
    pub pool: String,
    pub window_seconds: i64,
    pub window_end: UnixSeconds,
    #[serde(default = "default_stale_limit_min")]
    pub stale_limit_min: i64,
    #[serde(default)]
    pub burn_down_until: Option<UnixSeconds>,
    #[serde(default)]
    pub burn_cap_pct: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PoolReadingInput {
    pub pct: f64,
    pub reading_age_min: i64,
    pub source: String,
    #[serde(default)]
    pub pct_5h: Option<f64>,
    #[serde(default)]
    pub pace_5h: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NativePoolBudget {
    pub verdict: String,
    pub delta: f64,
    pub pct: f64,
    pub pct_5h: Option<f64>,
    pub pace_5h: Option<f64>,
    pub over_5h_pace: bool,
    pub reading_age_min: i64,
    pub room_points: f64,
    pub back_under_seconds: Option<UnixSeconds>,
    pub stale: bool,
    pub source: String,
    pub expected: f64,
}

/// Evaluates a single pool's spend pace against its linear window schedule.
pub fn evaluate_pool_pace(
    cfg: &PoolWindowConfig,
    reading: &PoolReadingInput,
    now: UnixSeconds,
) -> Result<NativePoolBudget, CoreError> {
    validate_non_empty("pool", &cfg.pool)?;
    validate_non_empty("source", &reading.source)?;

    if cfg.window_seconds <= 0 {
        return Err(CoreError::Refused(
            "window_seconds must be greater than 0".into(),
        ));
    }
    if cfg.stale_limit_min < 0 {
        return Err(CoreError::Refused(
            "stale_limit_min must be non-negative".into(),
        ));
    }
    if reading.reading_age_min < 0 {
        return Err(CoreError::Refused(
            "reading_age_min must be non-negative".into(),
        ));
    }

    validate_non_negative_finite("pct", reading.pct)?;
    if let Some(p) = reading.pct_5h {
        validate_non_negative_finite("pct_5h", p)?;
    }
    if let Some(pace) = reading.pace_5h {
        validate_non_negative_finite("pace_5h", pace)?;
    }
    if let Some(cap) = cfg.burn_cap_pct {
        validate_non_negative_finite("burn_cap_pct", cap)?;
    }

    let window_start = cfg.window_end.saturating_sub(cfg.window_seconds);
    let frac =
        ((now.saturating_sub(window_start)) as f64 / cfg.window_seconds as f64).clamp(0.0, 1.0);
    let expected = round2(frac * 100.0);
    let delta = round2(reading.pct - expected);
    let over_5h_pace = match (reading.pct_5h, reading.pace_5h) {
        (Some(p), Some(pace)) => p > pace,
        _ => false,
    };
    let stale = cfg.stale_limit_min > 0 && reading.reading_age_min > cfg.stale_limit_min;

    let burn_down_active = cfg.burn_down_until.is_some_and(|until| now <= until);
    let burn_cap = cfg.burn_cap_pct.unwrap_or(100.0).clamp(0.0, 100.0);

    let (verdict, room_points, back_under_seconds) =
        if burn_down_active && !over_5h_pace && !stale && reading.pct < burn_cap {
            ("push", round2((burn_cap - reading.pct).max(0.0)), None)
        } else if reading.pct >= 100.0 || over_5h_pace || delta > 5.0 {
            let back_under = if reading.pct < 100.0 && reading.pct > expected {
                let offset = ((reading.pct / 100.0) * cfg.window_seconds as f64)
                    .ceil()
                    .clamp(0.0, cfg.window_seconds as f64) as i64;
                Some(window_start.saturating_add(offset).min(cfg.window_end))
            } else {
                Some(cfg.window_end)
            };
            ("brake", 0.0, back_under)
        } else if delta < -3.0 && !stale {
            (
                "push",
                round2(((expected + 5.0).min(100.0) - reading.pct).max(0.0)),
                None,
            )
        } else if delta > 1.5 {
            (
                "coast",
                round2(((expected + 5.0).min(100.0) - reading.pct).max(0.0)),
                None,
            )
        } else {
            (
                "on-pace",
                round2(((expected + 5.0).min(100.0) - reading.pct).max(0.0)),
                None,
            )
        };

    Ok(NativePoolBudget {
        verdict: verdict.into(),
        delta,
        pct: reading.pct,
        pct_5h: reading.pct_5h,
        pace_5h: reading.pace_5h,
        over_5h_pace,
        reading_age_min: reading.reading_age_min,
        room_points,
        back_under_seconds,
        stale,
        source: reading.source.clone(),
        expected,
    })
}

/// Returns `Err(BUDGET_BRAKE_EXIT_CODE)` when spending must stop (`AUTO-1`).
pub fn allow_spend(budget: &NativePoolBudget) -> Result<(), i32> {
    if budget.verdict == "brake" || budget.over_5h_pace || budget.pct >= 100.0 {
        Err(BUDGET_BRAKE_EXIT_CODE)
    } else {
        Ok(())
    }
}

/// Evaluates all configured pools against a map of readings keyed by pool name.
pub fn evaluate_fleet_budget(
    configs: &[PoolWindowConfig],
    readings: &BTreeMap<String, PoolReadingInput>,
    now: UnixSeconds,
) -> Result<BTreeMap<String, NativePoolBudget>, CoreError> {
    let mut seen = std::collections::BTreeSet::new();
    let mut out = BTreeMap::new();
    for cfg in configs {
        validate_non_empty("pool", &cfg.pool)?;
        if !seen.insert(cfg.pool.as_str()) {
            return Err(CoreError::Refused(format!(
                "duplicate pool config `{}`",
                cfg.pool
            )));
        }
        if let Some(reading) = readings.get(&cfg.pool) {
            let budget = evaluate_pool_pace(cfg, reading, now)?;
            out.insert(cfg.pool.clone(), budget);
        }
    }
    Ok(out)
}
