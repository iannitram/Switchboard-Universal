//! REP-1: a chat thread's report reads its outcome, failure mode and pool from the last row that
//! is not the rolling summary. A move that fails after its summary call leaves the summary row
//! last in the thread; it is no turn, so it says nothing of how the thread went.

use switchboard_core::frontdoor::answer::SUMMARY_ROLE;
use switchboard_core::joblog::JobRow;
use switchboard_core::reports::from_thread;

fn turn(lane: &str, outcome: &str, mode: Option<&str>, tokens: u64) -> JobRow {
    JobRow {
        lane: Some(lane.to_string()),
        role: Some("assistant".to_string()),
        outcome: Some(outcome.to_string()),
        failure_mode: mode.map(str::to_string),
        tokens: Some(tokens),
        ..Default::default()
    }
}

/// The summary row as the front door stores it: no outcome, the tally of its call.
fn summary(lane: &str, tokens: u64) -> JobRow {
    JobRow {
        lane: Some(lane.to_string()),
        role: Some(SUMMARY_ROLE.to_string()),
        text: Some("So far: monads.".to_string()),
        tokens: Some(tokens),
        ..Default::default()
    }
}

#[test]
fn the_outcome_is_read_past_a_trailing_summary_row() {
    let rows = [
        turn("deepseek", "up", None, 10),
        turn("qwen", "down", Some("refused"), 20),
        summary("deepseek", 7),
    ];
    let report = from_thread("t", &rows);
    assert_eq!(report.outcome, "down");
    assert_eq!(report.failure_mode.as_deref(), Some("refused"));
    assert_eq!(report.cost.pool.as_deref(), Some("qwen"));
    // The summary call is still counted in the thread's cost.
    assert_eq!(report.cost.tokens, Some(37));
}

#[test]
fn a_summary_row_before_the_last_turn_changes_nothing() {
    let rows = [
        turn("deepseek", "up", None, 10),
        summary("deepseek", 7),
        turn("qwen", "down", None, 20),
    ];
    let report = from_thread("t", &rows);
    assert_eq!(report.outcome, "down");
    assert_eq!(report.cost.pool.as_deref(), Some("qwen"));
    assert_eq!(report.cost.tokens, Some(37));
}

#[test]
fn a_thread_of_only_a_summary_row_says_not_recorded() {
    let report = from_thread("t", &[summary("deepseek", 7)]);
    assert_eq!(report.outcome, "not recorded");
    assert_eq!(report.failure_mode, None);
    assert_eq!(report.cost.pool, None);
    assert_eq!(report.cost.tokens, Some(7));
}
