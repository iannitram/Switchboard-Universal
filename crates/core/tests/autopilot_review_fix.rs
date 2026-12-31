use switchboard_core::autopilot::review::{ReviewState, Rung};
use switchboard_core::autopilot::review_fix::{
    evaluate_review_fix_attempt, EscalationDecision, FixKind, ReviewAttemptInput, ReviewFixVerdict,
};
use switchboard_core::CoreError;

fn base_attempt(round: usize, state: ReviewState, verdict: ReviewFixVerdict) -> ReviewAttemptInput {
    ReviewAttemptInput {
        repo: "org/alpha".to_string(),
        pr: 17,
        expected_head_sha: "deadbeef1234".to_string(),
        reviewed_sha: "deadbeef1234".to_string(),
        round,
        state,
        verdict,
    }
}

#[test]
fn small_code_fix_at_30_loc_passes_immediately() {
    let input = base_attempt(
        1,
        ReviewState::Reviewing {
            rung: Rung::Easy,
            try_n: 1,
        },
        ReviewFixVerdict::Fixed {
            loc: 30,
            docs_or_tests_only: false,
        },
    );
    let advice = evaluate_review_fix_attempt(&input).unwrap();
    assert_eq!(advice.fix_kind, FixKind::SmallCodeFix);
    assert_eq!(advice.decision, EscalationDecision::ApprovePass);
}

#[test]
fn large_code_fix_at_31_loc_climbs_to_next_checker_rung() {
    let input = base_attempt(
        1,
        ReviewState::Reviewing {
            rung: Rung::Medium,
            try_n: 1,
        },
        ReviewFixVerdict::Fixed {
            loc: 31,
            docs_or_tests_only: false,
        },
    );
    let advice = evaluate_review_fix_attempt(&input).unwrap();
    assert_eq!(advice.fix_kind, FixKind::LargeCodeFix);
    assert_eq!(
        advice.decision,
        EscalationDecision::CheckFixWithHigherRung {
            fixer_rung: Rung::Medium,
            checker_rung: Rung::Hard,
            next_round: 2,
            next_state: ReviewState::CheckingFix {
                rung: Rung::Medium,
                try_n: 1,
            },
        }
    );
}

#[test]
fn docs_or_tests_only_exemption_passes_above_30_loc() {
    let input = base_attempt(
        1,
        ReviewState::Reviewing {
            rung: Rung::Easy,
            try_n: 1,
        },
        ReviewFixVerdict::Fixed {
            loc: 180,
            docs_or_tests_only: true,
        },
    );
    let advice = evaluate_review_fix_attempt(&input).unwrap();
    assert_eq!(advice.fix_kind, FixKind::DocsOrTestsOnlyFix);
    assert_eq!(advice.decision, EscalationDecision::ApprovePass);
}

#[test]
fn huge_u64_loc_does_not_truncate_below_30() {
    let huge = u64::from(u32::MAX) + 5;
    let input = base_attempt(
        1,
        ReviewState::Reviewing {
            rung: Rung::Easy,
            try_n: 1,
        },
        ReviewFixVerdict::Fixed {
            loc: huge,
            docs_or_tests_only: false,
        },
    );
    let advice = evaluate_review_fix_attempt(&input).unwrap();
    assert_eq!(advice.fix_kind, FixKind::LargeCodeFix);
    assert!(matches!(
        advice.decision,
        EscalationDecision::CheckFixWithHigherRung {
            checker_rung: Rung::Medium,
            ..
        }
    ));
}

#[test]
fn enforces_max_rounds_2_cap_on_unresolved_round_2() {
    // Round 2 PASS is still approved.
    let pass_r2 = base_attempt(
        2,
        ReviewState::CheckingFix {
            rung: Rung::Easy,
            try_n: 1,
        },
        ReviewFixVerdict::Pass,
    );
    assert_eq!(
        evaluate_review_fix_attempt(&pass_r2).unwrap().decision,
        EscalationDecision::ApprovePass
    );

    // Round 2 non-pass escalates to Waiting on you instead of scheduling round 3.
    let fail_r2 = base_attempt(
        2,
        ReviewState::Reviewing {
            rung: Rung::Medium,
            try_n: 1,
        },
        ReviewFixVerdict::Fixed {
            loc: 55,
            docs_or_tests_only: false,
        },
    );
    assert_eq!(
        evaluate_review_fix_attempt(&fail_r2).unwrap().decision,
        EscalationDecision::EscalateWaitingMaxRoundsReached
    );
}

#[test]
fn opus_large_fix_escalates_directly_to_fable_waiting() {
    let input = base_attempt(
        1,
        ReviewState::Reviewing {
            rung: Rung::Opus,
            try_n: 1,
        },
        ReviewFixVerdict::Fixed {
            loc: 45,
            docs_or_tests_only: false,
        },
    );
    let advice = evaluate_review_fix_attempt(&input).unwrap();
    assert_eq!(advice.decision, EscalationDecision::EscalateWaitingAtFable);
}

#[test]
fn refuses_sha_mismatch_bad_rounds_zero_loc_and_terminal_states() {
    let mut sha_mismatch = base_attempt(
        1,
        ReviewState::Reviewing {
            rung: Rung::Easy,
            try_n: 1,
        },
        ReviewFixVerdict::Pass,
    );
    sha_mismatch.reviewed_sha = "stale0000".to_string();
    assert!(matches!(
        evaluate_review_fix_attempt(&sha_mismatch),
        Err(CoreError::Refused(_))
    ));

    let round_zero = base_attempt(
        0,
        ReviewState::Reviewing {
            rung: Rung::Easy,
            try_n: 1,
        },
        ReviewFixVerdict::Pass,
    );
    assert!(matches!(
        evaluate_review_fix_attempt(&round_zero),
        Err(CoreError::Refused(_))
    ));

    let round_three = base_attempt(
        3,
        ReviewState::Reviewing {
            rung: Rung::Easy,
            try_n: 1,
        },
        ReviewFixVerdict::Pass,
    );
    assert!(matches!(
        evaluate_review_fix_attempt(&round_three),
        Err(CoreError::Refused(_))
    ));

    let zero_loc = base_attempt(
        1,
        ReviewState::Reviewing {
            rung: Rung::Easy,
            try_n: 1,
        },
        ReviewFixVerdict::Fixed {
            loc: 0,
            docs_or_tests_only: false,
        },
    );
    assert!(matches!(
        evaluate_review_fix_attempt(&zero_loc),
        Err(CoreError::Refused(_))
    ));

    let terminal = base_attempt(1, ReviewState::Passed, ReviewFixVerdict::Pass);
    assert!(matches!(
        evaluate_review_fix_attempt(&terminal),
        Err(CoreError::Refused(_))
    ));
}

#[test]
fn carbon_refuses_fable_as_automated_reviewer_rung() {
    let fable_attempt = base_attempt(
        1,
        ReviewState::Reviewing {
            rung: Rung::Fable,
            try_n: 1,
        },
        ReviewFixVerdict::Pass,
    );
    assert!(matches!(
        evaluate_review_fix_attempt(&fable_attempt),
        Err(CoreError::Refused(_))
    ));
}
