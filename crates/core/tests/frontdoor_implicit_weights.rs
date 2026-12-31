use switchboard_core::frontdoor::learned_weights::{
    compute_reviewer_fix_stats, parse_implicit_signal, pick_with_bounded_exploration,
    row_routing_weight, score_lanes_with_policy, ImplicitWeightPolicy, LaneCandidate,
};
use switchboard_core::frontdoor::sticky::Implicit;
use switchboard_core::joblog::JobRow;
use switchboard_core::CoreError;

fn chat_row(id: &str, lane: &str, model: &str, implicit: bool) -> JobRow {
    JobRow {
        id: Some(id.to_string()),
        lane: Some(lane.to_string()),
        model: Some(model.to_string()),
        implicit,
        ..JobRow::default()
    }
}

#[test]
fn default_policy_preserves_v1_zero_implicit_weights() {
    let policy = ImplicitWeightPolicy::default();
    for suffix in [
        "t1#implicit-opened-in-claude",
        "t1#implicit-re-asked",
        "t1#implicit-abandoned",
        "t1#implicit-copied-answer",
    ] {
        let row = chat_row(suffix, "gemini", "gemini-2.5-flash", true);
        assert_eq!(row_routing_weight(&row, &policy).unwrap(), Some(0.0));
    }
}

#[test]
fn parses_and_weights_post_v1_implicit_signals() {
    let policy = ImplicitWeightPolicy::post_v1_recommended();
    let opened = chat_row("t1#implicit-opened-in-claude", "gemini", "flash", true);
    let copied = chat_row("t1#implicit-copied-answer", "codex", "gpt-5", true);

    assert_eq!(
        parse_implicit_signal(&opened),
        Some(Implicit::OpenedInClaude)
    );
    assert_eq!(parse_implicit_signal(&copied), Some(Implicit::CopiedAnswer));
    assert_eq!(row_routing_weight(&opened, &policy).unwrap(), Some(-0.50));
    assert_eq!(row_routing_weight(&copied, &policy).unwrap(), Some(0.35));
}

#[test]
fn excludes_local_qwen_fallback_rows_from_teaching_routing() {
    let policy = ImplicitWeightPolicy::post_v1_recommended();
    let mut fallback_row = chat_row("t1:1", "qwen", "qwen3-30b", false);
    fallback_row.rating = Some("down".to_string());
    fallback_row.fallback = Some("gemini pool braked".to_string());

    assert_eq!(row_routing_weight(&fallback_row, &policy).unwrap(), None);

    let mut real_up = chat_row("t2:1", "qwen", "qwen3-30b", false);
    real_up.rating = Some("up".to_string());

    let scores = score_lanes_with_policy(&[fallback_row, real_up], &policy).unwrap();
    assert_eq!(scores.len(), 1);
    assert_eq!(scores[0].skipped_fallbacks, 1);
    assert_eq!(scores[0].explicit_samples, 1);
    assert_eq!(scores[0].mean_weight, 1.0);
}

#[test]
fn reviewer_fix_stats_honour_small_fix_loc_boundary() {
    let rows = vec![
        JobRow {
            lane: Some("qwen".into()),
            model: Some("qwen3".into()),
            outcome: Some("pass".into()),
            review_fix_loc: Some(0),
            ..JobRow::default()
        },
        JobRow {
            lane: Some("qwen".into()),
            model: Some("qwen3".into()),
            outcome: Some("pass".into()),
            review_fix_loc: Some(30),
            ..JobRow::default()
        },
        JobRow {
            lane: Some("qwen".into()),
            model: Some("qwen3".into()),
            outcome: Some("pass".into()),
            review_fix_loc: Some(31),
            ..JobRow::default()
        },
        JobRow {
            lane: Some("qwen".into()),
            model: Some("qwen3".into()),
            outcome: Some("fail".into()),
            review_fix_loc: None,
            ..JobRow::default()
        },
    ];

    let stats_map = compute_reviewer_fix_stats(&rows);
    let stats = &stats_map["qwen:qwen3"];
    assert_eq!(stats.clean_passes, 1);
    assert_eq!(stats.small_fix_passes, 1);
    assert_eq!(stats.large_fix_escalations, 1);
    assert_eq!(stats.hard_failures, 1);
    assert_eq!(stats.total(), 4);
    assert!((stats.strict_clean_share() - 0.25).abs() < 1e-9);
    assert!((stats.small_fix_pass_share() - 0.50).abs() < 1e-9);
}

#[test]
fn bounded_exploration_never_exceeds_configured_share() {
    let policy = ImplicitWeightPolicy {
        max_exploration_share: 0.10,
        ..ImplicitWeightPolicy::default()
    };
    let candidates = vec![
        LaneCandidate {
            lane: "codex".into(),
            model: "gpt-5".into(),
            score: 0.9,
            samples: 50,
        },
        LaneCandidate {
            lane: "qwen".into(),
            model: "qwen3".into(),
            score: 0.6,
            samples: 3,
        },
    ];

    let mut explored_count = 0usize;
    for slot in 0..10_000u64 {
        let pick = pick_with_bounded_exploration(&candidates, &policy, slot).unwrap();
        if pick.explored {
            explored_count += 1;
            assert_eq!(pick.lane, "qwen");
        } else {
            assert_eq!(pick.lane, "codex");
        }
    }
    assert_eq!(explored_count, 1_000);
}

#[test]
fn zero_exploration_policy_never_explores() {
    let policy = ImplicitWeightPolicy::default();
    let candidates = vec![
        LaneCandidate {
            lane: "codex".into(),
            model: "gpt-5".into(),
            score: 0.9,
            samples: 50,
        },
        LaneCandidate {
            lane: "qwen".into(),
            model: "qwen3".into(),
            score: 0.8,
            samples: 1,
        },
    ];
    for slot in 0..100u64 {
        let pick = pick_with_bounded_exploration(&candidates, &policy, slot).unwrap();
        assert!(!pick.explored);
        assert_eq!(pick.lane, "codex");
    }
}

#[test]
fn refuses_nan_infinite_or_out_of_range_policy_weights() {
    for bad in [
        ImplicitWeightPolicy {
            opened_in_claude: f64::NAN,
            ..Default::default()
        },
        ImplicitWeightPolicy {
            re_asked: f64::INFINITY,
            ..Default::default()
        },
        ImplicitWeightPolicy {
            abandoned: -1.5,
            ..Default::default()
        },
        ImplicitWeightPolicy {
            copied_answer: 1.2,
            ..Default::default()
        },
        ImplicitWeightPolicy {
            max_exploration_share: 0.30,
            ..Default::default()
        },
        ImplicitWeightPolicy {
            max_exploration_share: -0.01,
            ..Default::default()
        },
    ] {
        assert!(matches!(bad.validate(), Err(CoreError::Refused(_))));
    }
}

#[test]
fn refuses_empty_or_non_finite_exploration_candidates() {
    let policy = ImplicitWeightPolicy::default();
    assert!(matches!(
        pick_with_bounded_exploration(&[], &policy, 0),
        Err(CoreError::Refused(_))
    ));
    let bad = [LaneCandidate {
        lane: "qwen".into(),
        model: "qwen3".into(),
        score: f64::NAN,
        samples: 1,
    }];
    assert!(matches!(
        pick_with_bounded_exploration(&bad, &policy, 0),
        Err(CoreError::Refused(_))
    ));
}

#[test]
fn carbon_refuses_duplicate_candidates_and_filters_chat_rows_and_conflicts() {
    use switchboard_core::joblog::RowSource;

    let policy = ImplicitWeightPolicy::post_v1_recommended();
    let dup = vec![
        LaneCandidate {
            lane: "codex".into(),
            model: "gpt-5".into(),
            score: 0.9,
            samples: 10,
        },
        LaneCandidate {
            lane: "codex".into(),
            model: "gpt-5".into(),
            score: 0.8,
            samples: 1,
        },
    ];
    assert!(matches!(
        pick_with_bounded_exploration(&dup, &policy, 0),
        Err(CoreError::Refused(_))
    ));

    // Contradictory explicit row (rating="up" + moved=true) yields None rather than skewing.
    let mut conflict = chat_row("t1:1", "gemini", "flash", false);
    conflict.rating = Some("up".into());
    conflict.moved = Some(true);
    assert_eq!(row_routing_weight(&conflict, &policy).unwrap(), None);

    // Chat-sourced row never pollutes ledger ReviewerFixStats.
    let chat_pass = JobRow {
        lane: Some("gemini".into()),
        model: Some("flash".into()),
        outcome: Some("pass".into()),
        source: RowSource::Chat,
        ..JobRow::default()
    };
    assert!(compute_reviewer_fix_stats(&[chat_pass]).is_empty());
}
