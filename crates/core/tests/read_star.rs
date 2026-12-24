//! The Star read model (`read::star`): one issue's facts with its closing PR and job in flight,
//! the not-there and no-snapshot answers, and the warnings a ledger or a corrupt snapshot leaves.

use std::path::{Path, PathBuf};

use serde_json::json;
use switchboard_core::github::snapshot::SnapshotStore;
use switchboard_core::github::{Issue, PullRequest, RepoSnapshot, ReviewVerdict};
use switchboard_core::joblog::read_ledger;
use switchboard_core::read::star::{load, StarAnswer, StarFactsPr};
use switchboard_core::sky::jobs::in_flight;

fn data_dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sb-read-star-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// `owner/good` with #2 open (`size:m`) and PR #10 that closes it.
fn save_good(data: &Path) {
    let snap = RepoSnapshot {
        repo: "owner/good".to_string(),
        issues: vec![Issue {
            number: 2,
            title: "Core two".to_string(),
            state: "open".to_string(),
            labels: vec!["size:m".to_string()],
            ..Issue::default()
        }],
        pulls: vec![PullRequest {
            number: 10,
            state: "open".to_string(),
            head_sha: "abc".to_string(),
            closes: vec![2],
            verdicts: vec![ReviewVerdict {
                verdict: "PASS".to_string(),
                sha: "abc".to_string(),
                needs_me: false,
            }],
            ci_on_head: "success".to_string(),
            ..PullRequest::default()
        }],
        ..RepoSnapshot::default()
    };
    SnapshotStore::new(data).save(&snap).unwrap();
}

/// A ledger file in `data` with one job started on `good#2` and not ended.
fn save_ledger(data: &Path) -> PathBuf {
    let path = data.join("jobs.jsonl");
    let start = json!({ "event": "start", "id": "good#2", "lane": "build",
        "machine": "one", "attempt": 2 });
    std::fs::write(&path, format!("{start}\n")).unwrap();
    path
}

#[test]
fn an_open_issue_with_a_closing_pr_gives_its_facts() {
    let dir = data_dir("facts");
    save_good(&dir);
    let empty = dir.join("empty.jsonl");
    std::fs::write(&empty, "").unwrap();

    let answer = load(&dir, Some(&[empty]), "good", 2).unwrap();

    let star = answer.star.expect("the star");
    assert_eq!(star.repo, "owner/good");
    assert_eq!(star.number, 2);
    assert_eq!(star.title, "Core two");
    assert_eq!(star.state, "open");
    assert_eq!(star.labels, ["size:m"]);
    assert_eq!(star.size.as_deref(), Some("m"));
    assert_eq!(
        star.pr,
        Some(StarFactsPr {
            number: 10,
            state: "open".to_string(),
            review: Some("PASS".to_string()),
            ci: "success".to_string(),
        })
    );
    assert_eq!(star.job, Some(None));
    assert!(!answer.no_snapshot);
    assert!(answer.warnings.is_empty());
}

#[test]
fn a_job_in_flight_is_the_text_in_flight_gives() {
    let dir = data_dir("job");
    save_good(&dir);
    let files = [save_ledger(&dir)];

    let star = load(&dir, Some(&files), "owner/good", 2)
        .unwrap()
        .star
        .expect("the star");

    let events = read_ledger(&files).unwrap();
    let jobs = in_flight(&events, &["owner/good".to_string()]);
    assert_eq!(jobs.len(), 1);
    assert_eq!(star.job, Some(Some(jobs[0].job.clone())));
}

#[test]
fn no_ledger_is_a_job_not_read() {
    let dir = data_dir("noledger");
    save_good(&dir);

    let answer = load(&dir, None, "good", 2).unwrap();

    assert_eq!(answer.star.expect("the star").job, None);
    assert!(answer.warnings.is_empty());
}

#[test]
fn a_ledger_that_does_not_read_is_a_warning_beside_the_star() {
    let dir = data_dir("badledger");
    save_good(&dir);
    let good = save_ledger(&dir);
    let folder = dir.join("folder.jsonl");
    std::fs::create_dir(&folder).unwrap();
    let files = [good, folder.clone()];

    let answer = load(&dir, Some(&files), "good", 2).unwrap();

    assert_eq!(answer.star.expect("the star").job, None);
    assert_eq!(answer.warnings.len(), 1);
    assert_eq!(answer.warnings[0].file, folder.display().to_string());
    let error = read_ledger(&files).expect_err("a folder does not read");
    assert_eq!(answer.warnings[0].reason, error.to_string());
}

fn assert_not_there(answer: StarAnswer) {
    assert!(answer.star.is_none());
    assert!(!answer.no_snapshot);
}

#[test]
fn an_unknown_issue_or_repo_is_none_and_not_no_snapshot() {
    let dir = data_dir("unknown");
    save_good(&dir);

    assert_not_there(load(&dir, None, "good", 99).unwrap());
    assert_not_there(load(&dir, None, "owner/nope", 2).unwrap());
}

#[test]
fn no_snapshot_is_no_snapshot() {
    let dir = data_dir("none");

    let answer = load(&dir, None, "good", 2).unwrap();

    assert!(answer.star.is_none());
    assert!(answer.no_snapshot);
}

#[test]
fn a_corrupt_snapshot_of_another_repo_is_a_warning_beside_the_star() {
    let dir = data_dir("corrupt");
    save_good(&dir);
    let bad = SnapshotStore::new(&dir).path_for("owner/bad");
    std::fs::write(&bad, "[1, 2").unwrap();

    let answer = load(&dir, None, "good", 2).unwrap();

    assert_eq!(answer.star.expect("the star").repo, "owner/good");
    assert_eq!(answer.warnings.len(), 1);
    assert_eq!(answer.warnings[0].file, bad.display().to_string());
}
