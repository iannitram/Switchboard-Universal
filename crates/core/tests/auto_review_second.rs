//! AUTO-3: the second review. The review pass follows `review::next_review`: a PR gets at most 2
//! reviews, and a review that ended with no verdict is one of them. A fake starter stands in for
//! the fleet.

use serde_json::{json, Value};
use std::path::PathBuf;
use switchboard_core::autopilot::passes::{
    review_brief, review_fleet_job, review_job_id, review_pass, review_round_job, AutopilotState,
    DryStarter, JobStarter, STATE_FILE,
};
use switchboard_core::autopilot::review::Rung;
use switchboard_core::github::{Issue, PullRequest, RepoSnapshot, ReviewVerdict};
use switchboard_core::CoreError;

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

/// Says yes to the lanes in `allow`, answers `finished` with `ended`, logs every question and
/// every start.
struct FakeStarter {
    allow: Vec<String>,
    ended: Result<bool, CoreError>,
    carried: bool,
    asked: Vec<String>,
    finished_asked: Vec<String>,
    carried_asked: Vec<(String, u64)>,
    jobs: Vec<(Value, String)>,
}

impl FakeStarter {
    fn ending(ended: Result<bool, CoreError>) -> Self {
        FakeStarter {
            allow: strings(&["chatgpt", "gemini", "claudeapi"]),
            ended,
            carried: false,
            asked: Vec::new(),
            finished_asked: Vec::new(),
            carried_asked: Vec::new(),
            jobs: Vec::new(),
        }
    }
}

impl JobStarter for FakeStarter {
    fn may_spend(&mut self, lane: &str) -> Result<bool, CoreError> {
        self.asked.push(lane.to_string());
        Ok(self.allow.iter().any(|l| l == lane))
    }
    fn start(&mut self, job: &Value, brief: &str) -> Result<(), CoreError> {
        self.jobs.push((job.clone(), brief.to_string()));
        Ok(())
    }
    fn finished(&mut self, job_id: &str) -> Result<bool, CoreError> {
        self.finished_asked.push(job_id.to_string());
        self.ended.clone()
    }
    fn carried_over(&mut self, repo: &str, pr: &PullRequest) -> bool {
        self.carried_asked.push((repo.to_string(), pr.number));
        self.carried
    }
}

fn pr(number: u64, labels: &[&str], closes: &[u64]) -> PullRequest {
    PullRequest {
        draft: false,
        number,
        title: format!("PR {number}"),
        state: "open".into(),
        head_sha: format!("sha{number}"),
        head_ref: format!("sat/{number}"),
        labels: strings(labels),
        closes: closes.to_vec(),
        verdicts: vec![],
        ci_on_head: "success".into(),
    }
}

fn issue(number: u64, labels: &[&str]) -> Issue {
    Issue {
        number,
        title: format!("Issue {number}"),
        state: "open".into(),
        labels: strings(labels),
        ..Default::default()
    }
}

/// `iannitram/demo` with issue 12 (`size:easy`) and PR 7 from the Strix Halo computer, built
/// by Qwen, closing 12.
fn demo() -> RepoSnapshot {
    RepoSnapshot {
        repo: "iannitram/demo".into(),
        read_at: 1_000,
        issues: vec![issue(12, &["size:easy", "kind:wiring"])],
        pulls: vec![pr(7, &["by:strix-halo", "model:qwen3-coder"], &[12])],
        ..Default::default()
    }
}

fn with_verdict(verdict: &str, sha: &str, needs_me: bool) -> RepoSnapshot {
    let mut snap = demo();
    snap.pulls[0].verdicts = vec![ReviewVerdict {
        verdict: verdict.into(),
        sha: sha.into(),
        needs_me,
    }];
    snap
}

/// The state after round 1 was started for PR 7.
fn one_started() -> AutopilotState {
    AutopilotState {
        reviews_started: strings(&["iannitram/demo#7"]),
        ..Default::default()
    }
}

fn pass_over(
    snap: &RepoSnapshot,
    state: &mut AutopilotState,
    starter: &mut FakeStarter,
) -> Result<Vec<String>, CoreError> {
    review_pass(std::slice::from_ref(snap), "strix-halo", state, starter)
}

fn none() -> Vec<String> {
    Vec::new()
}

/// `snap` as read again at `read_at`.
fn read_at(mut snap: RepoSnapshot, read_at: i64) -> RepoSnapshot {
    snap.read_at = read_at;
    snap
}

#[test]
fn a_stale_pass_after_an_ended_review_starts_round_two_at_once() {
    let mut state = one_started();
    state.reviews_ended = strings(&["iannitram/demo#7@1"]);
    let mut starter = FakeStarter::ending(Ok(false));
    let started = pass_over(
        &with_verdict("PASS", "old", false),
        &mut state,
        &mut starter,
    );
    assert_eq!(started, Ok(strings(&["review-demo-7-r2"])));
    assert!(starter.finished_asked.is_empty());
    assert_eq!(starter.carried_asked, [("iannitram/demo".to_string(), 7)]);
    let (job, brief) = &starter.jobs[0];
    assert_eq!(
        *job,
        review_round_job("iannitram/demo", 7, 12, Rung::Easy, "qwen", "chatgpt", 2)
    );
    assert_eq!(*brief, review_brief("iannitram/demo", 7, 12, "sha7"));
    assert_eq!(
        state.reviews_started,
        strings(&["iannitram/demo#7", "iannitram/demo#7@2"])
    );
}

#[test]
fn a_running_review_starts_none_and_asks_no_budget() {
    let mut state = one_started();
    let mut starter = FakeStarter::ending(Ok(false));
    for _ in 0..3 {
        assert_eq!(pass_over(&demo(), &mut state, &mut starter), Ok(none()));
    }
    assert_eq!(starter.finished_asked, strings(&["review-demo-7"; 3]));
    assert!(state.reviews_ended.is_empty());
    assert!(starter.asked.is_empty());
    assert!(starter.jobs.is_empty());
}

#[test]
fn an_ended_review_with_no_verdict_starts_round_two_one_poll_later() {
    let mut state = one_started();
    let mut starter = FakeStarter::ending(Ok(true));
    assert_eq!(pass_over(&demo(), &mut state, &mut starter), Ok(none()));
    assert_eq!(state.reviews_ended, strings(&["iannitram/demo#7@1"]));
    assert!(starter.asked.is_empty());

    let mut posted = state.clone();
    assert_eq!(
        pass_over(
            &read_at(with_verdict("PASS", "sha7", false), 2_000),
            &mut posted,
            &mut starter
        ),
        Ok(none())
    );
    assert!(posted.reviews_ended_read.is_empty(), "the round is over");
    posted.reviews_ended_read = state.reviews_ended_read.clone();
    assert_eq!(posted, state);

    assert_eq!(
        pass_over(&read_at(demo(), 2_000), &mut state, &mut starter),
        Ok(strings(&["review-demo-7-r2"]))
    );
    assert!(state.reviews_ended_read.is_empty());
}

#[test]
fn a_second_pass_over_the_same_stored_snapshot_starts_no_round_two() {
    let mut state = one_started();
    let mut starter = FakeStarter::ending(Ok(true));
    for _ in 0..3 {
        assert_eq!(pass_over(&demo(), &mut state, &mut starter), Ok(none()));
    }
    assert_eq!(state.reviews_ended, strings(&["iannitram/demo#7@1"]));
    assert_eq!(
        state.reviews_ended_read,
        [("iannitram/demo#7@1".to_string(), 1_000)]
    );
    assert!(starter.asked.is_empty());
    assert_eq!(starter.finished_asked, strings(&["review-demo-7"]));
}

#[test]
fn a_failed_job_is_the_passes_error_once_and_round_two_follows() {
    let why = CoreError::Refused("launcher died".into());
    let mut state = one_started();
    let mut starter = FakeStarter::ending(Err(why.clone()));
    assert_eq!(pass_over(&demo(), &mut state, &mut starter), Err(why));
    assert_eq!(state.reviews_ended, strings(&["iannitram/demo#7@1"]));
    assert!(starter.jobs.is_empty());
    assert_eq!(
        pass_over(&demo(), &mut state, &mut starter),
        Ok(strings(&["review-demo-7-r2"]))
    );
}

#[test]
fn no_third_review_after_round_two_ended_with_no_verdict() {
    let mut state = one_started();
    let mut starter = FakeStarter::ending(Ok(true));
    pass_over(&demo(), &mut state, &mut starter).unwrap();
    pass_over(&read_at(demo(), 2_000), &mut state, &mut starter).unwrap();
    assert_eq!(starter.jobs.len(), 1);
    for read in [3_000, 4_000, 5_000] {
        let snap = read_at(demo(), read);
        assert_eq!(pass_over(&snap, &mut state, &mut starter), Ok(none()));
    }
    assert_eq!(starter.jobs.len(), 1);
    assert_eq!(
        state.reviews_ended,
        strings(&["iannitram/demo#7@1", "iannitram/demo#7@2"])
    );
    for round in ["iannitram/demo#7", "iannitram/demo#7@2"] {
        assert!(state.reviews_started.contains(&round.to_string()));
    }
    assert!(!state.reviews_started.iter().any(|k| k.ends_with("@3")));
    assert_eq!(
        starter.finished_asked,
        strings(&["review-demo-7", "review-demo-7-r2"])
    );
}

#[test]
fn a_carried_over_pass_starts_none_and_asks_no_budget() {
    let mut state = one_started();
    state.reviews_ended = strings(&["iannitram/demo#7@1"]);
    let mut starter = FakeStarter::ending(Ok(true));
    starter.carried = true;
    let snap = with_verdict("PASS", "old", false);
    assert_eq!(pass_over(&snap, &mut state, &mut starter), Ok(none()));
    assert_eq!(starter.carried_asked.len(), 1);
    assert!(starter.asked.is_empty());
    assert!(starter.jobs.is_empty());
}

#[test]
fn carried_over_is_asked_only_for_a_stale_pass_of_an_ended_review() {
    let mut starter = FakeStarter::ending(Ok(false));
    for snap in [
        with_verdict("PASS", "sha7", false),
        with_verdict("FAIL", "old", false),
    ] {
        let mut state = one_started();
        state.reviews_ended = strings(&["iannitram/demo#7@1"]);
        pass_over(&snap, &mut state, &mut starter).unwrap();
    }
    pass_over(
        &with_verdict("PASS", "old", false),
        &mut one_started(),
        &mut starter,
    )
    .unwrap();
    assert!(starter.carried_asked.is_empty());
}

#[test]
fn a_dry_run_asks_the_real_starter_about_a_carried_over_pass() {
    let mut state = one_started();
    state.reviews_ended = strings(&["iannitram/demo#7@1"]);
    let mut inner = FakeStarter::ending(Ok(true));
    inner.carried = true;
    let started = review_pass(
        &[with_verdict("PASS", "old", false)],
        "strix-halo",
        &mut state,
        &mut DryStarter { inner: &mut inner },
    );
    assert_eq!(started, Ok(none()));
    assert_eq!(inner.carried_asked.len(), 1);
}

#[test]
fn a_braked_pool_records_no_second_review_and_the_next_poll_asks_again() {
    let mut state = one_started();
    state.reviews_ended = strings(&["iannitram/demo#7@1"]);
    let mut starter = FakeStarter::ending(Ok(true));
    starter.allow.clear();
    for _ in 0..2 {
        assert_eq!(pass_over(&demo(), &mut state, &mut starter), Ok(none()));
    }
    assert_eq!(state.reviews_started, strings(&["iannitram/demo#7"]));
    assert_eq!(
        starter.asked,
        strings(&[
            "chatgpt",
            "gemini",
            "claudeapi",
            "chatgpt",
            "gemini",
            "claudeapi"
        ])
    );
}

#[test]
fn a_fail_that_needs_me_starts_none() {
    let mut state = one_started();
    state.reviews_ended = strings(&["iannitram/demo#7@1"]);
    let mut starter = FakeStarter::ending(Ok(true));
    let snap = with_verdict("FAIL", "sha7", true);
    assert_eq!(pass_over(&snap, &mut state, &mut starter), Ok(none()));
    assert!(starter.asked.is_empty());
}

#[test]
fn another_prs_rounds_are_not_counted() {
    let mut state = AutopilotState {
        reviews_started: strings(&["iannitram/demo#70", "iannitram/demo#70@2"]),
        ..Default::default()
    };
    let mut starter = FakeStarter::ending(Ok(true));
    assert_eq!(
        pass_over(&demo(), &mut state, &mut starter),
        Ok(strings(&["review-demo-7"]))
    );
}

#[test]
fn round_one_is_the_old_job_and_a_later_round_says_again() {
    let first = review_fleet_job("iannitram/demo", 7, 12, Rung::Easy, "qwen", "chatgpt");
    assert_eq!(
        first,
        json!({
            "kind": "adversarial-review-pr-diff",
            "repo": "iannitram/demo",
            "pr": 7,
            "issue": 12,
            "rung": "easy",
            "try": 1,
            "not_service": "qwen",
            "brief": "exact",
            "reads": ["diff", "issue"],
            "id": "review-demo-7",
            "title": "Review iannitram/demo#7 (closes #12)",
            "size": "S",
            "base": "main",
            "est_minutes": 20,
            "verify": [],
            "files_allowed": [],
            "lane": "chatgpt"
        })
    );
    let round = |n| review_round_job("iannitram/demo", 7, 12, Rung::Easy, "qwen", "chatgpt", n);
    assert_eq!(round(1), first);
    let second = round(2);
    assert_eq!(second["id"], "review-demo-7-r2");
    assert_eq!(second["try"], 2);
    assert_eq!(
        second["title"],
        "Review iannitram/demo#7 again (closes #12)"
    );
    assert_eq!(review_job_id("iannitram/demo", 7, 1), "review-demo-7");
    assert_eq!(review_job_id("iannitram/demo", 7, 2), "review-demo-7-r2");
    assert_eq!(review_job_id("o/my repo", 3, 2), "review-my-repo-3-r2");
}

#[test]
fn a_state_file_without_the_ended_list_loads_empty() {
    let dir: PathBuf = std::env::temp_dir().join(format!("sb-auto3-ended-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join(STATE_FILE),
        r#"{"reviews_started":["iannitram/demo#7"]}"#,
    )
    .unwrap();
    assert_eq!(AutopilotState::load(&dir), Ok(one_started()));
    std::fs::remove_dir_all(&dir).unwrap();
}
