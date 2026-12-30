//! IT-4, WAIT-1: a PR with no PASS on its head after its 2 reviews files a bug in the PR's repo
//! through the create queue, and a Waiting on you item links to it. A fake starter stands in for
//! the fleet.

use serde_json::Value;
use std::path::PathBuf;
use switchboard_core::autopilot::passes::{
    after_poll_with, record_capped, review_pass_capped, AfterPoll, AutopilotState, Capped,
    JobStarter, PollOutcome, PollPasses,
};
use switchboard_core::autopilot::run::{run_poll_passes, status, status_text, Pass, RunEnv};
use switchboard_core::clock::FixedClock;
use switchboard_core::github::queue::Create;
use switchboard_core::github::snapshot::SnapshotStore;
use switchboard_core::github::transport::{GitHubTransport, RestAnswer};
use switchboard_core::github::{Issue, PullRequest, RepoSnapshot, ReviewVerdict};
use switchboard_core::it::{ladder_out_create, ladder_out_title};
use switchboard_core::waiting::{ladder_out_item, Item, LocalItems, Source};
use switchboard_core::CoreError;

const SEARCH: &str = "https://github.com/iannitram/demo/issues?q=is%3Aissue+in%3Atitle+%22PR+7+has+no+PASS+after+2+reviews%22";

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("sb-it4-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

/// Records what `file_issue` was given; fails the filing for the repo and title in `fail_on`.
#[derive(Default)]
struct FakeStarter {
    filed: Vec<Create>,
    fail_on: Option<String>,
}

impl JobStarter for FakeStarter {
    fn may_spend(&mut self, _: &str) -> Result<bool, CoreError> {
        panic!("a capped PR asks for no budget");
    }
    fn start(&mut self, _: &Value, _: &str) -> Result<(), CoreError> {
        panic!("a capped PR starts no job");
    }
    fn finished(&mut self, _: &str) -> Result<bool, CoreError> {
        Ok(true)
    }
    fn file_issue(&mut self, create: &Create) -> Result<(), CoreError> {
        if let Create::Issue { title, .. } = create {
            if self.fail_on.as_ref() == Some(title) {
                return Err(CoreError::Refused("queue down".into()));
            }
        }
        self.filed.push(create.clone());
        Ok(())
    }
}

fn pr(number: u64) -> PullRequest {
    let fail = || ReviewVerdict {
        verdict: "FAIL".into(),
        sha: format!("sha{number}"),
        needs_me: false,
    };
    PullRequest {
        draft: false,
        number,
        title: format!("PR {number}"),
        state: "open".into(),
        head_sha: format!("sha{number}"),
        head_ref: format!("sat/{number}"),
        labels: strings(&["by:strix-halo", "model:qwen3-coder"]),
        closes: vec![12],
        verdicts: vec![fail(), fail()],
        ci_on_head: "success".into(),
    }
}

/// `iannitram/demo` with issue 12 labelled `labels` and PR 7 closing it, two FAILs on its head.
fn demo(labels: &[&str]) -> RepoSnapshot {
    RepoSnapshot {
        repo: "iannitram/demo".into(),
        read_at: 1_000,
        issues: vec![Issue {
            number: 12,
            title: "Issue 12".into(),
            state: "open".into(),
            labels: strings(labels),
            ..Default::default()
        }],
        pulls: vec![pr(7)],
        ..Default::default()
    }
}

fn two_reviews(prs: &[u64]) -> AutopilotState {
    let mut state = AutopilotState::default();
    for pr in prs {
        state.reviews_started.push(format!("iannitram/demo#{pr}"));
        state.reviews_started.push(format!("iannitram/demo#{pr}@2"));
        state.reviews_ended.push(format!("iannitram/demo#{pr}@1"));
        state.reviews_ended.push(format!("iannitram/demo#{pr}@2"));
    }
    state
}

fn bug() -> Create {
    ladder_out_create("iannitram/demo", 12, 7, &strings(&["feature:sky"])).unwrap()
}

fn row(bug_filed: bool) -> Capped {
    Capped {
        repo: "iannitram/demo".into(),
        pr: 7,
        issue: 12,
        bug_filed,
        at: 1_000,
    }
}

type Answer = Result<(Vec<String>, Vec<Capped>), CoreError>;

fn pass_over(snap: &RepoSnapshot, state: &mut AutopilotState, starter: &mut FakeStarter) -> Answer {
    review_pass_capped(std::slice::from_ref(snap), "strix-halo", state, starter)
}

#[test]
fn the_bug_is_the_ladder_out_bug_in_the_prs_repo() {
    assert_eq!(ladder_out_title(7), "PR 7 has no PASS after 2 reviews");
    let Create::Issue {
        repo,
        title,
        body,
        labels,
        milestone,
    } = bug()
    else {
        panic!("not an issue");
    };
    assert_eq!(repo, "iannitram/demo");
    assert_eq!(title, "PR 7 has no PASS after 2 reviews");
    assert!(body.contains("#12"), "{body}");
    assert_eq!(labels, strings(&["bug", "feature:sky"]));
    assert_eq!(milestone, None);
    assert_eq!(ladder_out_create("o/r", 1, 2, &[]), None);
}

#[test]
fn a_capped_pr_files_one_bug_once() {
    let mut state = two_reviews(&[7]);
    let mut starter = FakeStarter::default();
    let snap = demo(&["size:easy", "feature:sky"]);
    assert_eq!(
        pass_over(&snap, &mut state, &mut starter),
        Ok((vec![], vec![row(true)]))
    );
    assert_eq!(starter.filed, [bug()]);
    assert_eq!(
        state.reviews_started.last().map(String::as_str),
        Some("iannitram/demo#7!cap")
    );
    assert_eq!(
        pass_over(&snap, &mut state, &mut starter),
        Ok((vec![], vec![]))
    );
    assert_eq!(starter.filed.len(), 1);
}

#[test]
fn two_reviews_with_no_verdict_cap_the_pr_the_same_way() {
    let mut state = two_reviews(&[7]);
    let mut starter = FakeStarter::default();
    let mut snap = demo(&["feature:sky"]);
    snap.pulls[0].verdicts.clear();
    assert_eq!(
        pass_over(&snap, &mut state, &mut starter),
        Ok((vec![], vec![row(true)]))
    );
    assert_eq!(starter.filed, [bug()]);
    assert!(state
        .reviews_started
        .contains(&"iannitram/demo#7!cap".to_string()));
}

#[test]
fn without_exactly_one_feature_label_no_bug_is_filed_and_the_item_links_the_pr() {
    for labels in [&["size:easy"][..], &["feature:sky", "feature:waiting"][..]] {
        let mut state = two_reviews(&[7]);
        let mut starter = FakeStarter::default();
        assert_eq!(
            pass_over(&demo(labels), &mut state, &mut starter),
            Ok((vec![], vec![row(false)]))
        );
        assert!(starter.filed.is_empty());
    }
    assert_eq!(
        ladder_out_item("iannitram/demo", 7, 12, false, 5),
        Item {
            what: "Review iannitram/demo#7".into(),
            why: "No PASS after 2 reviews. No bug was filed: issue #12 does not carry exactly one feature: label.".into(),
            source: Source::LadderOut {
                repo: "iannitram/demo".into(),
                pr: 7
            },
            link: "https://github.com/iannitram/demo/pull/7".into(),
            action: "Open PR".into(),
            since: 5,
        }
    );
}

#[test]
fn record_capped_keeps_one_item_and_its_since_until_the_pr_settles() {
    let data = temp_dir("record");
    let local = LocalItems::new(&data);
    let snaps = [demo(&["feature:sky"])];
    record_capped(&data, &snaps, &[]).unwrap();
    assert!(!data.join("waiting").exists());
    record_capped(&data, &snaps, &[row(true)]).unwrap();
    record_capped(
        &data,
        &snaps,
        &[Capped {
            at: 9_000,
            ..row(true)
        }],
    )
    .unwrap();
    let item = Item {
        what: "Review iannitram/demo#7".into(),
        why: "No PASS after 2 reviews. A bug was filed in iannitram/demo.".into(),
        source: Source::LadderOut {
            repo: "iannitram/demo".into(),
            pr: 7,
        },
        link: SEARCH.into(),
        action: "Open bug".into(),
        since: 1_000,
    };
    assert_eq!(local.load().unwrap(), std::slice::from_ref(&item));
    record_capped(&data, &snaps, &[]).unwrap();
    assert_eq!(local.load().unwrap(), [item]);
    for settled in ["merged", "closed"] {
        record_capped(&data, &snaps, &[row(true)]).unwrap();
        let mut done = demo(&["feature:sky"]);
        done.pulls[0].state = settled.into();
        record_capped(&data, &[done], &[]).unwrap();
        assert!(local.load().unwrap().is_empty(), "{settled}");
    }
}

#[test]
fn an_item_stays_while_its_pr_is_off_a_list_of_prs_cut_short() {
    let data = temp_dir("cut-short");
    let local = LocalItems::new(&data);
    record_capped(&data, &[demo(&["feature:sky"])], &[row(true)]).unwrap();
    let mut cut = demo(&["feature:sky"]);
    cut.pulls.clear();
    cut.partial = strings(&["pulls"]);
    record_capped(&data, std::slice::from_ref(&cut), &[]).unwrap();
    assert_eq!(local.load().unwrap().len(), 1, "the PR may still be open");
    cut.partial.clear();
    record_capped(&data, &[cut], &[]).unwrap();
    assert!(
        local.load().unwrap().is_empty(),
        "a whole list lacks the PR"
    );
}

fn poll(data: &PathBuf, starter: &mut FakeStarter, dry_run: bool) -> PollOutcome {
    let which = PollPasses {
        review: true,
        roadmap: false,
        dry_run,
    };
    let mut ctx = AfterPoll {
        data_dir: data,
        machine: Some("strix-halo"),
        starter,
    };
    after_poll_with(&mut ctx, which).unwrap()
}

fn data_with(name: &str, snap: &RepoSnapshot, prs: &[u64]) -> PathBuf {
    let data = temp_dir(name);
    SnapshotStore::new(&data).save(snap).unwrap();
    two_reviews(prs).save(&data).unwrap();
    data
}

#[test]
fn a_poll_records_the_item_and_a_dry_run_records_and_files_nothing() {
    let data = data_with("poll", &demo(&["feature:sky"]), &[7]);
    let mut starter = FakeStarter::default();
    let dry = poll(&data, &mut starter, true);
    assert_eq!(dry.review_capped, [row(true)]);
    assert!(starter.filed.is_empty());
    assert!(!data.join("waiting").exists());
    assert_eq!(AutopilotState::load(&data).unwrap(), two_reviews(&[7]));

    let real = poll(&data, &mut starter, false);
    assert_eq!(real.review_error, None);
    assert_eq!(real.review_capped, [row(true)]);
    assert_eq!(starter.filed, [bug()]);
    let items = LocalItems::new(&data).load().unwrap();
    assert_eq!(
        items,
        [ladder_out_item("iannitram/demo", 7, 12, true, 1_000)]
    );
}

#[test]
fn a_filing_error_is_the_passes_error_and_records_nothing_for_that_pr() {
    let data = data_with("error", &demo(&["feature:sky"]), &[7]);
    let mut starter = FakeStarter {
        fail_on: Some(ladder_out_title(7)),
        ..Default::default()
    };
    let out = poll(&data, &mut starter, false);
    assert_eq!(
        out.review_error,
        Some(CoreError::Refused("queue down".into()))
    );
    assert!(out.review_capped.is_empty());
    assert_eq!(AutopilotState::load(&data).unwrap(), two_reviews(&[7]));
    assert!(LocalItems::new(&data).load().unwrap().is_empty());
}

#[test]
fn a_later_error_keeps_the_item_of_a_bug_already_filed() {
    let mut snap = demo(&["feature:sky"]);
    snap.pulls.push(pr(9));
    let data = data_with("later", &snap, &[7, 9]);
    let mut starter = FakeStarter {
        fail_on: Some(ladder_out_title(9)),
        ..Default::default()
    };
    let out = poll(&data, &mut starter, false);
    assert!(out.review_error.is_some());
    assert_eq!(out.review_capped, [row(true)]);
    assert_eq!(
        LocalItems::new(&data).load().unwrap(),
        [ladder_out_item("iannitram/demo", 7, 12, true, 1_000)]
    );
    let state = AutopilotState::load(&data).unwrap();
    assert!(state
        .reviews_started
        .contains(&"iannitram/demo#7!cap".to_string()));
    assert!(!state
        .reviews_started
        .contains(&"iannitram/demo#9!cap".to_string()));
}

#[test]
fn a_damaged_waiting_file_is_the_review_error() {
    let data = data_with("damaged", &demo(&["feature:sky"]), &[7]);
    std::fs::create_dir_all(data.join("waiting")).unwrap();
    std::fs::write(data.join("waiting").join("local.json"), "[oops").unwrap();
    let out = poll(&data, &mut FakeStarter::default(), false);
    assert!(
        matches!(out.review_error, Some(CoreError::Parse(_))),
        "{out:?}"
    );
}

#[test]
fn an_item_that_could_not_be_saved_is_added_at_a_later_poll_and_the_bug_filed_once() {
    let data = data_with("owed", &demo(&["feature:sky"]), &[7]);
    let file = data.join("waiting").join("local.json");
    std::fs::create_dir_all(data.join("waiting")).unwrap();
    std::fs::write(&file, "[oops").unwrap();
    let mut starter = FakeStarter::default();
    assert!(poll(&data, &mut starter, false).review_error.is_some());
    assert_eq!(starter.filed, [bug()]);

    std::fs::remove_file(&file).unwrap();
    let mut later = demo(&["feature:sky"]);
    later.read_at = 2_000;
    SnapshotStore::new(&data).save(&later).unwrap();
    for _ in 0..2 {
        let out = poll(&data, &mut starter, false);
        assert_eq!(out.review_error, None);
        assert!(out.review_capped.is_empty());
        assert_eq!(
            LocalItems::new(&data).load().unwrap(),
            [ladder_out_item("iannitram/demo", 7, 12, true, 2_000)]
        );
    }
    assert_eq!(starter.filed.len(), 1);
}

/// The poll passes here read nothing from GitHub.
struct NoGitHub;

impl GitHubTransport for NoGitHub {
    fn graphql(&self, _: &str, _: &Value) -> Result<Value, CoreError> {
        panic!("no read is expected");
    }
    fn rest_get(&self, _: &str, _: Option<&str>) -> Result<RestAnswer, CoreError> {
        panic!("no read is expected");
    }
}

#[test]
fn an_item_that_cannot_be_saved_fails_the_pass_that_ran_and_the_roadmap_pass_is_not_called_unrun() {
    for (which, failed) in [
        (&[Pass::Review, Pass::Roadmap][..], "review"),
        (&[Pass::Roadmap][..], "roadmap"),
    ] {
        let data = data_with(failed, &demo(&["feature:sky"]), &[7]);
        std::fs::create_dir_all(data.join("waiting")).unwrap();
        std::fs::write(data.join("waiting").join("local.json"), "[oops").unwrap();
        let clock = FixedClock::at(1_000);
        let env = RunEnv {
            data_dir: &data,
            pipeline_root: &data,
            dev_root: &data,
            machine: Some("strix-halo"),
            clock: &clock,
            utc_offset_secs: None,
            transport: &NoGitHub,
            dry_run: false,
            lock_wait: std::time::Duration::ZERO,
            backup: &|_| Ok(Vec::new()),
        };
        let reports = run_poll_passes(&env, which, &mut FakeStarter::default()).unwrap();
        assert_eq!(reports.len(), which.len());
        for report in &reports {
            assert_eq!(report.failed(), report.pass == failed, "{report:?}");
            assert!(report.notes.is_empty(), "{report:?}");
        }
    }
}

#[test]
fn the_status_counts_the_reviews_and_not_the_cap_mark() {
    let data = temp_dir("status");
    let mut state = two_reviews(&[7]);
    state.reviews_started.push("iannitram/demo#7!cap".into());
    state.save(&data).unwrap();
    let status = status(&data, None, 1_000, None).unwrap();
    assert_eq!(
        status["state"]["reviews_started"],
        serde_json::json!(["iannitram/demo#7", "iannitram/demo#7@2"])
    );
    assert!(status_text(&status).contains("reviews started: 2\n"));
}
