use std::collections::BTreeMap;
use switchboard_core::fleet_native::budget::{
    allow_spend, evaluate_fleet_budget, evaluate_pool_pace, PoolReadingInput, PoolWindowConfig,
    BUDGET_BRAKE_EXIT_CODE,
};
use switchboard_core::CoreError;

fn base_cfg(pool: &str) -> PoolWindowConfig {
    PoolWindowConfig {
        pool: pool.into(),
        window_seconds: 1000,
        window_end: 2000,
        stale_limit_min: 120,
        burn_down_until: None,
        burn_cap_pct: None,
    }
}

#[test]
fn on_pace_and_coast_allow_spend() {
    let cfg = base_cfg("claude");
    let reading = PoolReadingInput {
        pct: 50.0,
        reading_age_min: 5,
        source: "meter".into(),
        pct_5h: None,
        pace_5h: None,
    };
    let b = evaluate_pool_pace(&cfg, &reading, 1500).unwrap();
    assert_eq!(b.verdict, "on-pace");
    assert_eq!(b.expected, 50.0);
    assert_eq!(b.delta, 0.0);
    assert_eq!(b.room_points, 5.0);
    assert_eq!(b.back_under_seconds, None);
    assert!(!b.stale);
    assert_eq!(allow_spend(&b), Ok(()));

    let coast_reading = PoolReadingInput {
        pct: 52.5,
        ..reading
    };
    let coast = evaluate_pool_pace(&cfg, &coast_reading, 1500).unwrap();
    assert_eq!(coast.verdict, "coast");
    assert_eq!(allow_spend(&coast), Ok(()));
}

#[test]
fn brake_reports_back_under_and_exit_75() {
    let cfg = base_cfg("codex");
    let reading = PoolReadingInput {
        pct: 60.0,
        reading_age_min: 10,
        source: "meter".into(),
        pct_5h: None,
        pace_5h: None,
    };
    let b = evaluate_pool_pace(&cfg, &reading, 1500).unwrap();
    assert_eq!(b.verdict, "brake");
    assert_eq!(b.delta, 10.0);
    assert_eq!(b.room_points, 0.0);
    assert_eq!(b.back_under_seconds, Some(1600));
    assert_eq!(allow_spend(&b), Err(BUDGET_BRAKE_EXIT_CODE));
    assert_eq!(BUDGET_BRAKE_EXIT_CODE, 75);
}

#[test]
fn push_is_suppressed_when_reading_is_stale() {
    let cfg = base_cfg("claude");
    let fresh = PoolReadingInput {
        pct: 40.0,
        reading_age_min: 15,
        source: "meter".into(),
        pct_5h: None,
        pace_5h: None,
    };
    let b_fresh = evaluate_pool_pace(&cfg, &fresh, 1500).unwrap();
    assert_eq!(b_fresh.verdict, "push");
    assert!(!b_fresh.stale);
    assert_eq!(b_fresh.room_points, 15.0);

    let stale = PoolReadingInput {
        reading_age_min: 121,
        ..fresh
    };
    let b_stale = evaluate_pool_pace(&cfg, &stale, 1500).unwrap();
    assert_eq!(b_stale.verdict, "on-pace");
    assert!(b_stale.stale);
}

#[test]
fn burn_down_overrides_weekly_brake_until_deadline() {
    let mut cfg = base_cfg("codex");
    cfg.burn_down_until = Some(1600);
    cfg.burn_cap_pct = Some(90.0);
    let reading = PoolReadingInput {
        pct: 80.0,
        reading_age_min: 5,
        source: "meter".into(),
        pct_5h: Some(10.0),
        pace_5h: Some(20.0),
    };
    let active = evaluate_pool_pace(&cfg, &reading, 1500).unwrap();
    assert_eq!(active.verdict, "push");
    assert_eq!(active.room_points, 10.0);
    assert_eq!(active.back_under_seconds, None);
    assert_eq!(allow_spend(&active), Ok(()));

    let expired = evaluate_pool_pace(&cfg, &reading, 1601).unwrap();
    assert_eq!(expired.verdict, "brake");
    assert_eq!(allow_spend(&expired), Err(75));
}

#[test]
fn five_hour_pace_overrun_always_brakes_even_in_burn_down() {
    let mut cfg = base_cfg("claude");
    cfg.burn_down_until = Some(2000);
    cfg.burn_cap_pct = Some(95.0);
    let reading = PoolReadingInput {
        pct: 40.0,
        reading_age_min: 2,
        source: "meter".into(),
        pct_5h: Some(35.0),
        pace_5h: Some(30.0),
    };
    let b = evaluate_pool_pace(&cfg, &reading, 1500).unwrap();
    assert!(b.over_5h_pace);
    assert_eq!(b.verdict, "brake");
    assert_eq!(allow_spend(&b), Err(75));
}

#[test]
fn rejects_invalid_numbers_and_evaluates_fleet_map() {
    let mut cfg = base_cfg("claude");
    let reading = PoolReadingInput {
        pct: f64::NAN,
        reading_age_min: 0,
        source: "meter".into(),
        pct_5h: None,
        pace_5h: None,
    };
    assert!(matches!(
        evaluate_pool_pace(&cfg, &reading, 1500),
        Err(CoreError::Refused(_))
    ));

    let neg = PoolReadingInput {
        pct: -1.0,
        ..reading.clone()
    };
    assert!(matches!(
        evaluate_pool_pace(&cfg, &neg, 1500),
        Err(CoreError::Refused(_))
    ));

    cfg.window_seconds = 0;
    assert!(matches!(
        evaluate_pool_pace(
            &cfg,
            &PoolReadingInput {
                pct: 10.0,
                ..reading
            },
            1500
        ),
        Err(CoreError::Refused(_))
    ));

    let configs = vec![base_cfg("claude"), base_cfg("codex")];
    let mut readings = BTreeMap::new();
    readings.insert(
        "claude".into(),
        PoolReadingInput {
            pct: 45.0,
            reading_age_min: 5,
            source: "meter".into(),
            pct_5h: None,
            pace_5h: None,
        },
    );
    let map = evaluate_fleet_budget(&configs, &readings, 1500).unwrap();
    assert_eq!(map.len(), 1);
    assert_eq!(map["claude"].verdict, "push");
}

#[test]
fn rejects_duplicate_pool_configs_and_stale_burn_down() {
    let dup = vec![base_cfg("claude"), base_cfg("claude")];
    let readings = BTreeMap::new();
    assert!(matches!(
        evaluate_fleet_budget(&dup, &readings, 1500),
        Err(CoreError::Refused(_))
    ));

    let mut cfg = base_cfg("codex");
    cfg.burn_down_until = Some(1600);
    cfg.burn_cap_pct = Some(90.0);
    let stale_reading = PoolReadingInput {
        pct: 80.0,
        reading_age_min: 180,
        source: "meter".into(),
        pct_5h: None,
        pace_5h: None,
    };
    let b = evaluate_pool_pace(&cfg, &stale_reading, 1500).unwrap();
    assert!(b.stale);
    assert_eq!(b.verdict, "brake");
    assert_eq!(allow_spend(&b), Err(75));
}
