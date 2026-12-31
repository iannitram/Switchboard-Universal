use std::collections::BTreeMap;

use serde_json::json;
use switchboard_core::abilities::AbilitiesIndex;
use switchboard_core::fleet_native::budget::{
    evaluate_fleet_budget, NativePoolBudget, PoolReadingInput, PoolWindowConfig,
};
use switchboard_core::fleet_native::pick::{NativeJobCandidate, PickDecision};
use switchboard_core::fleet_native::run_lane::{
    resolve_picked_lane_run, PickedLaneDecision, PickedLaneLock, PickedLaneRunRequest,
};
use switchboard_core::CoreError;

fn sample_abilities() -> AbilitiesIndex {
    AbilitiesIndex::from_json(&json!({
        "build-easy": {
            "label": "Build Easy",
            "needs": ["cargo"],
            "request": false,
            "first": ["qwen", "gemini", "codex"],
            "writes": true,
            "ok": {
                "qwen": { "model": "qwen3-coder" },
                "gemini": { "model": "gemini-helium" },
                "codex": { "model": "gpt-codex" }
            }
        }
    }))
    .expect("valid abilities")
}

fn sample_job() -> NativeJobCandidate {
    NativeJobCandidate {
        id: "org/alpha#42".to_string(),
        kind: "build-easy".to_string(),
        repo: "org/alpha".to_string(),
        needs: vec!["cargo".to_string()],
        never_on: vec!["broken-box".to_string()],
        not_on: vec!["quiet-laptop".to_string()],
    }
}

fn sample_budgets(gemini_pct: f64) -> BTreeMap<String, NativePoolBudget> {
    let cfgs = vec![PoolWindowConfig {
        pool: "gemini".to_string(),
        window_seconds: 10_000,
        window_end: 10_000,
        stale_limit_min: 120,
        burn_down_until: None,
        burn_cap_pct: None,
    }];
    let mut readings = BTreeMap::new();
    readings.insert(
        "gemini".to_string(),
        PoolReadingInput {
            pct: gemini_pct,
            reading_age_min: 5,
            source: "probe".to_string(),
            pct_5h: None,
            pace_5h: None,
        },
    );
    evaluate_fleet_budget(&cfgs, &readings, 5_000).expect("budgets")
}

#[test]
fn honours_pre_picked_lane_without_repicking_earlier_service() {
    let abilities = sample_abilities();
    let budgets = sample_budgets(20.0);
    let req = PickedLaneRunRequest {
        machine: "worker-a".to_string(),
        quiet_hours: false,
        machine_needs: vec!["cargo".to_string()],
        allowed_lanes: vec![
            "qwen".to_string(),
            "gemini".to_string(),
            "codex".to_string(),
        ],
        job: sample_job(),
        picked: Some(PickedLaneLock {
            job_id: "org/alpha#42".to_string(),
            lane: "gemini".to_string(),
            model: "gemini-helium".to_string(),
        }),
        allow_repick_on_brake: false,
    };

    let got = resolve_picked_lane_run(&req, &abilities, &budgets).expect("honour picked");
    assert_eq!(
        got,
        PickedLaneDecision::HonouredPicked {
            job_id: "org/alpha#42".to_string(),
            lane: "gemini".to_string(),
            model: "gemini-helium".to_string(),
        }
    );
    assert_eq!(got.exit_code(), 0);
}

#[test]
fn braked_pre_picked_lane_returns_exit_75_or_repicks_when_enabled() {
    let abilities = sample_abilities();
    let braked = sample_budgets(95.0);
    let mut req = PickedLaneRunRequest {
        machine: "worker-a".to_string(),
        quiet_hours: false,
        machine_needs: vec!["cargo".to_string()],
        allowed_lanes: vec!["gemini".to_string(), "codex".to_string()],
        job: sample_job(),
        picked: Some(PickedLaneLock {
            job_id: "org/alpha#42".to_string(),
            lane: "gemini".to_string(),
            model: "gemini-helium".to_string(),
        }),
        allow_repick_on_brake: false,
    };

    let locked_out = resolve_picked_lane_run(&req, &abilities, &braked).unwrap();
    assert_eq!(locked_out.exit_code(), 75);
    let is_braked = matches!(locked_out, PickedLaneDecision::BrakedPickedLane { .. });
    assert!(is_braked);

    req.allow_repick_on_brake = true;
    let repicked = resolve_picked_lane_run(&req, &abilities, &braked).unwrap();
    assert_eq!(repicked.exit_code(), 0);
    assert_eq!(
        repicked,
        PickedLaneDecision::Repicked {
            decision: PickDecision::Picked {
                job_id: "org/alpha#42".to_string(),
                lane: "codex".to_string(),
                model: "gpt-codex".to_string(),
            },
        }
    );
}

#[test]
fn carbon_run_lane_enforces_never_on_and_rejects_forged_model_or_job_mismatch() {
    let abilities = sample_abilities();
    let budgets = sample_budgets(10.0);

    let never_on_req = PickedLaneRunRequest {
        machine: "broken-box".to_string(),
        quiet_hours: false,
        machine_needs: vec!["cargo".to_string()],
        allowed_lanes: vec!["gemini".to_string()],
        job: sample_job(),
        picked: Some(PickedLaneLock {
            job_id: "org/alpha#42".to_string(),
            lane: "gemini".to_string(),
            model: "gemini-helium".to_string(),
        }),
        allow_repick_on_brake: true,
    };
    let denied = resolve_picked_lane_run(&never_on_req, &abilities, &budgets).unwrap();
    assert_eq!(denied.exit_code(), 4);

    let forged_model = PickedLaneRunRequest {
        machine: "worker-a".to_string(),
        quiet_hours: false,
        machine_needs: vec!["cargo".to_string()],
        allowed_lanes: vec!["gemini".to_string()],
        job: sample_job(),
        picked: Some(PickedLaneLock {
            job_id: "org/alpha#42".to_string(),
            lane: "gemini".to_string(),
            model: "forged-expensive-opus".to_string(),
        }),
        allow_repick_on_brake: false,
    };
    let res_forged = resolve_picked_lane_run(&forged_model, &abilities, &budgets);
    assert!(matches!(res_forged, Err(CoreError::Refused(_))));

    let bad_id = PickedLaneRunRequest {
        picked: Some(PickedLaneLock {
            job_id: "org/alpha#99".to_string(),
            lane: "gemini".to_string(),
            model: "gemini-helium".to_string(),
        }),
        ..forged_model
    };
    let res_bad_id = resolve_picked_lane_run(&bad_id, &abilities, &budgets);
    assert!(matches!(res_bad_id, Err(CoreError::Refused(_))));
}
