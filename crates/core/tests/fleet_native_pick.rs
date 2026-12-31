use serde_json::json;
use switchboard_core::abilities::AbilitiesIndex;
use switchboard_core::fleet_native::pick::{
    classify_done_card, pick_next_job, NativeFailureClass, NativeJobCandidate, PickDecision,
};
use switchboard_core::CoreError;

fn abilities() -> AbilitiesIndex {
    AbilitiesIndex::from_json(&json!({
        "build": {
            "label": "Build",
            "needs": ["rust"],
            "request": false,
            "first": ["claude", "codex"],
            "writes": true,
            "ok": {
                "claude": { "model": "claude-sonnet" },
                "codex": { "model": "gpt-5-codex" }
            }
        },
        "gpu_bench": {
            "label": "GPU Bench",
            "needs": ["cuda"],
            "request": false,
            "writes": false,
            "ok": {
                "codex": { "model": "gpt-5-codex" }
            }
        }
    }))
    .unwrap()
}

fn job(id: &str, kind: &str, never_on: &[&str], not_on: &[&str]) -> NativeJobCandidate {
    NativeJobCandidate {
        id: id.into(),
        kind: kind.into(),
        repo: "org/alpha".into(),
        needs: vec![],
        never_on: never_on.iter().map(|s| (*s).into()).collect(),
        not_on: not_on.iter().map(|s| (*s).into()).collect(),
    }
}

#[test]
fn picks_first_allowed_lane() {
    let d = pick_next_job(
        "strix-halo",
        false,
        &["rust".into()],
        &["codex".into()],
        &abilities(),
        &[job("j1", "build", &[], &[])],
    )
    .unwrap();
    assert_eq!(
        d,
        PickDecision::Picked {
            job_id: "j1".into(),
            lane: "codex".into(),
            model: "gpt-5-codex".into()
        }
    );
    assert_eq!(d.exit_code(), 0);
}

#[test]
fn never_on_excludes_alias_outside_quiet_hours() {
    let d = pick_next_job(
        "strix-halo",
        false,
        &["rust".into()],
        &["claude".into(), "codex".into()],
        &abilities(),
        &[job("j-z13", "build", &["Z13"], &[])],
    )
    .unwrap();
    assert_eq!(d, PickDecision::EmptyQueue { exit_code: 4 });
}

#[test]
fn not_on_applies_only_in_quiet_hours() {
    let q = [job("jq", "build", &[], &["mac-mini"])];
    assert!(matches!(
        pick_next_job(
            "mac-mini",
            false,
            &["rust".into()],
            &["claude".into()],
            &abilities(),
            &q
        )
        .unwrap(),
        PickDecision::Picked { .. }
    ));
    assert_eq!(
        pick_next_job(
            "mac-mini",
            true,
            &["rust".into()],
            &["claude".into()],
            &abilities(),
            &q
        )
        .unwrap(),
        PickDecision::EmptyQueue { exit_code: 4 }
    );
}

#[test]
fn no_budget_returns_exit_3_even_when_first_is_omitted() {
    let d = pick_next_job(
        "desktop-3090ti",
        false,
        &["cuda".into()],
        &[],
        &abilities(),
        &[job("jg", "gpu_bench", &[], &[])],
    )
    .unwrap();
    assert_eq!(
        d,
        PickDecision::NoBudget {
            exit_code: 3,
            tried_lanes: vec!["codex".into()]
        }
    );
}

#[test]
fn unmet_needs_falls_through_and_reports_exit_5() {
    let q = [
        job("jg", "gpu_bench", &[], &[]),
        job("jb", "build", &[], &[]),
    ];
    let p = pick_next_job(
        "mac-mini",
        false,
        &["rust".into()],
        &["claude".into()],
        &abilities(),
        &q,
    )
    .unwrap();
    assert_eq!(
        p,
        PickDecision::Picked {
            job_id: "jb".into(),
            lane: "claude".into(),
            model: "claude-sonnet".into()
        }
    );
    let u = pick_next_job(
        "mac-mini",
        false,
        &[],
        &["claude".into(), "codex".into()],
        &abilities(),
        &q[..1],
    )
    .unwrap();
    assert_eq!(
        u,
        PickDecision::UnmetNeeds {
            exit_code: 5,
            job_id: "jg".into(),
            missing: vec!["cuda".into()]
        }
    );
}

#[test]
fn rejects_empty_machine_and_unknown_kind() {
    assert!(matches!(
        pick_next_job("", false, &[], &[], &abilities(), &[]),
        Err(CoreError::Refused(_))
    ));
    assert!(matches!(
        pick_next_job(
            "mac-mini",
            false,
            &[],
            &[],
            &abilities(),
            &[job("j1", "nope", &[], &[])]
        ),
        Err(CoreError::Refused(_))
    ));
    // Trailing invalid job is caught upfront even when an earlier job is pickable.
    assert!(matches!(
        pick_next_job(
            "strix-halo",
            false,
            &["rust".into()],
            &["claude".into()],
            &abilities(),
            &[job("j1", "build", &[], &[]), job("j2", "unknown", &[], &[])]
        ),
        Err(CoreError::Refused(_))
    ));
}

#[test]
fn classify_done_card_covers_all_classes() {
    assert_eq!(
        classify_done_card("pass", None),
        NativeFailureClass::CleanPass
    );
    assert_eq!(
        classify_done_card(" OK ", Some("")),
        NativeFailureClass::CleanPass
    );
    assert_eq!(
        classify_done_card("done", None),
        NativeFailureClass::CleanPass
    );
    for m in [
        "rate_limit",
        "429",
        "lock_timeout",
        "transport",
        "budget_brake",
    ] {
        assert_eq!(
            classify_done_card("failed", Some(m)),
            NativeFailureClass::FleetError
        );
    }
    assert_eq!(
        classify_done_card("TIMEOUT", None),
        NativeFailureClass::FleetError
    );
    assert_eq!(
        classify_done_card("failed", Some("test_failure")),
        NativeFailureClass::CodingFailure
    );
    assert_eq!(
        classify_done_card("pass", Some("verify_failed")),
        NativeFailureClass::CodingFailure
    );
}
