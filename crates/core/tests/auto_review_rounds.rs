//! AUTO-3: the round rule of the review ladder. At most `MAX_ROUNDS` reviews for a PR, a review
//! that ended with no verdict being one of them.

use switchboard_core::autopilot::review::{next_review, Next, MAX_ROUNDS};
use switchboard_core::github::ReviewVerdict;

fn pass(sha: &str) -> ReviewVerdict {
    ReviewVerdict {
        verdict: "PASS".into(),
        sha: sha.into(),
        needs_me: false,
    }
}

fn fail(sha: &str, needs_me: bool) -> ReviewVerdict {
    ReviewVerdict {
        verdict: "FAIL".into(),
        sha: sha.into(),
        needs_me,
    }
}

#[test]
fn a_new_pr_starts_round_one_and_a_running_review_starts_nothing() {
    assert_eq!(MAX_ROUNDS, 2);
    assert_eq!(
        next_review(0, false, &[], "h", false),
        Next::Start { round: 1 }
    );
    assert_eq!(next_review(1, true, &[], "h", false), Next::Nothing);
}

#[test]
fn reviews_that_ended_with_no_verdict_use_up_their_rounds() {
    assert_eq!(
        next_review(1, false, &[], "h", false),
        Next::Start { round: 2 }
    );
    assert_eq!(next_review(2, false, &[], "h", false), Next::CapHit);
}

#[test]
fn a_pass_on_the_head_is_never_reviewed_again() {
    for rounds in 0..=2 {
        assert_eq!(
            next_review(rounds, false, &[pass("h")], "h", false),
            Next::Nothing,
            "rounds {rounds}"
        );
    }
}

#[test]
fn a_pass_on_an_older_commit_counts_only_when_carried_over() {
    let old = [pass("old")];
    for rounds in 0..=2 {
        assert_eq!(
            next_review(rounds, false, &old, "h", true),
            Next::Nothing,
            "rounds {rounds}"
        );
    }
    assert_eq!(
        next_review(0, false, &old, "h", false),
        Next::Start { round: 1 }
    );
    assert_eq!(
        next_review(1, false, &old, "h", false),
        Next::Start { round: 2 }
    );
    assert_eq!(next_review(2, false, &old, "h", false), Next::CapHit);
}

#[test]
fn a_fail_that_needs_me_on_the_head_starts_nothing() {
    for rounds in 0..=2 {
        assert_eq!(
            next_review(rounds, false, &[fail("h", true)], "h", false),
            Next::Nothing,
            "rounds {rounds}"
        );
    }
}

#[test]
fn a_fail_on_the_head_without_needs_me_gets_the_second_round_of_our_own_review() {
    let verdicts = [fail("h", false)];
    assert_eq!(next_review(0, false, &verdicts, "h", false), Next::Nothing);
    assert_eq!(
        next_review(1, false, &verdicts, "h", false),
        Next::Start { round: 2 }
    );
    assert_eq!(next_review(2, false, &verdicts, "h", false), Next::CapHit);
}

#[test]
fn a_fail_on_an_older_commit_is_unsettled() {
    for needs_me in [false, true] {
        let verdicts = [fail("old", needs_me)];
        assert_eq!(
            next_review(1, false, &verdicts, "h", false),
            Next::Start { round: 2 }
        );
        assert_eq!(next_review(2, false, &verdicts, "h", false), Next::CapHit);
    }
}

#[test]
fn only_the_latest_verdict_counts() {
    let verdicts = [fail("old", false), pass("h")];
    assert_eq!(next_review(2, false, &verdicts, "h", false), Next::Nothing);
}

#[test]
fn a_running_review_or_an_unknown_verdict_starts_nothing() {
    for verdicts in [vec![], vec![pass("old")], vec![fail("h", false)]] {
        for rounds in 1..=2 {
            assert_eq!(
                next_review(rounds, true, &verdicts, "h", false),
                Next::Nothing,
                "{rounds} {verdicts:?}"
            );
        }
    }
    let odd = [ReviewVerdict {
        verdict: "MAYBE".into(),
        sha: "old".into(),
        needs_me: false,
    }];
    assert_eq!(next_review(1, false, &odd, "h", false), Next::Nothing);
}

#[test]
fn a_second_review_that_ended_with_no_verdict_after_a_stale_pass_hits_the_cap() {
    assert_eq!(
        next_review(2, false, &[pass("old")], "h", false),
        Next::CapHit
    );
}
