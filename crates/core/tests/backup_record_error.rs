//! BAK-2, AUTO-5 (#585): a backup that was written or refused, but whose record in Waiting on
//! you failed, says both things in its error; an error that came in is passed back as it came.

use std::path::PathBuf;
use switchboard_core::autopilot::run::{add_backups, PassReport};
use switchboard_core::backup::{BackupOutcome, Manifest, RepoBackup};
use switchboard_core::backup_run::record_outcomes;
use switchboard_core::CoreError;

const NOW: i64 = 1_794_139_200;
const ALPHA: &str = "owner/alpha";
const BETA: &str = "owner/beta";
const GAMMA: &str = "owner/gamma";

fn scratch(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sb-585-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// `<data>/waiting/local.json` as a folder: the items file can be neither read nor replaced, so
/// Waiting on you cannot be recorded on any platform. (`<data>/waiting` as a file is not enough:
/// Windows answers "not found" for a path under a file, which reads as an empty list.)
fn unrecordable(tag: &str) -> PathBuf {
    let data = scratch(tag);
    std::fs::create_dir_all(data.join("waiting").join("local.json")).unwrap();
    data
}

fn written(repo: &str) -> RepoBackup {
    let manifest = Manifest {
        repo: repo.to_string(),
        taken_at: "2026-11-08T12:00:00Z".to_string(),
        refs: 3,
        issues: 0,
        open_issues: 0,
        pulls: 0,
        open_pulls: 0,
        merged_pulls: 0,
        comments: 0,
        labels: 0,
        label_assignments: 0,
        milestones: 0,
        releases: 0,
        closed_without_pr: 0,
        wiki: false,
        bundle_hash: String::new(),
        resolved_repo: None,
    };
    (repo.to_string(), Ok(BackupOutcome::Written(manifest)))
}

fn refused(repo: &str) -> RepoBackup {
    let reason = "fewer issues".to_string();
    (repo.to_string(), Ok(BackupOutcome::Refused(reason)))
}

fn failed(repo: &str) -> RepoBackup {
    (repo.to_string(), Err(CoreError::GitHub("boom".to_string())))
}

/// The text of an `Err(CoreError::Io(..))`, or a panic naming what came back.
fn io_text(outcome: &Result<BackupOutcome, CoreError>) -> &str {
    match outcome {
        Err(CoreError::Io(text)) => text,
        other => panic!("expected an Io error, got {other:?}"),
    }
}

#[test]
fn a_written_backup_that_cannot_be_recorded_says_it_was_written() {
    let data = unrecordable("written");
    let backups = data.join("backups");
    let out = record_outcomes(&data, &backups, vec![written(ALPHA)], NOW);
    assert_eq!(out[0].0, ALPHA);
    let text = io_text(&out[0].1);
    assert!(
        text.starts_with(
            "owner/alpha: the backup was written, but it could not be recorded in Waiting on you: "
        ),
        "{text}"
    );
    // The record's own error follows the colon and is not empty.
    assert!(text.len() > "owner/alpha: the backup was written, but it could not be recorded in Waiting on you: ".len());
    std::fs::remove_dir_all(&data).ok();
}

#[test]
fn a_refused_backup_that_cannot_be_recorded_says_it_was_refused_and_why() {
    let data = unrecordable("refused");
    let backups = data.join("backups");
    let out = record_outcomes(&data, &backups, vec![refused(ALPHA)], NOW);
    let text = io_text(&out[0].1);
    assert!(
        text.starts_with(
            "owner/alpha: the backup was refused (fewer issues), and that could not be recorded in Waiting on you: "
        ),
        "{text}"
    );
    std::fs::remove_dir_all(&data).ok();
}

#[test]
fn each_repo_gets_its_own_error_and_an_error_that_came_in_is_unchanged() {
    let data = unrecordable("each");
    let backups = data.join("backups");
    let came_in = vec![written(ALPHA), refused(BETA), failed(GAMMA)];
    let out = record_outcomes(&data, &backups, came_in, NOW);
    let repos: Vec<&str> = out.iter().map(|(repo, _)| repo.as_str()).collect();
    assert_eq!(repos, [ALPHA, BETA, GAMMA]);
    // Two records fail in the one call: each repo's error names that repo and its own outcome.
    let alpha = io_text(&out[0].1);
    assert!(
        alpha.starts_with("owner/alpha: the backup was written, but it could not be recorded"),
        "{alpha}"
    );
    let beta = io_text(&out[1].1);
    assert!(
        beta.starts_with("owner/beta: the backup was refused (fewer issues), and that could not"),
        "{beta}"
    );
    // The error that came in keeps its kind and its text.
    match &out[2].1 {
        Err(CoreError::GitHub(text)) => assert_eq!(text, "boom"),
        other => panic!("expected the GitHub error that came in, got {other:?}"),
    }
    std::fs::remove_dir_all(&data).ok();
}

#[test]
fn the_weekly_report_row_is_an_error_with_both_facts_and_the_pass_fails() {
    let data = unrecordable("report");
    let backups = data.join("backups");
    let outcomes = record_outcomes(&data, &backups, vec![written(ALPHA)], NOW);
    let mut report = PassReport::default();
    add_backups(&mut report, Ok(outcomes));

    assert!(report.failed());
    assert_eq!(report.backups.len(), 1);
    assert_eq!(report.backups[0].repo, ALPHA);
    assert_eq!(report.backups[0].outcome, "error");
    // The row's note is the error's own text: its Display puts "file: " before the payload.
    let note = report.backups[0].note.clone().unwrap();
    assert!(
        note.starts_with(
            "file: owner/alpha: the backup was written, but it could not be recorded in Waiting on you: "
        ),
        "{note}"
    );
    std::fs::remove_dir_all(&data).ok();
}
