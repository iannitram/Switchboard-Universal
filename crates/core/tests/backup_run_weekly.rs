//! BAK-2, AUTO-5: the weekly backup records its outcomes, so a refused one is in Waiting on
//! you and a written one clears it. No test here reaches GitHub.

use std::path::{Path, PathBuf};
use switchboard_core::backup::{BackupOutcome, Manifest, RepoBackup};
use switchboard_core::backup_run::{backup_all_recorded, folder, record_outcomes};
use switchboard_core::settings::Settings;
use switchboard_core::waiting::{refused_backup_item, Item, LocalItems};
use switchboard_core::CoreError;

const NOW: i64 = 1_794_139_200;
const ALPHA: &str = "owner/alpha";
const BETA: &str = "owner/beta";
const GAMMA: &str = "owner/gamma";

fn scratch(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sb-weekly-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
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

fn item(backups: &Path, repo: &str) -> Item {
    refused_backup_item(repo, "fewer issues", &folder(backups, repo), NOW)
}

#[test]
fn a_refused_outcome_waits_on_me() {
    let (data, backups) = (scratch("refused"), scratch("refused-backups"));
    let back = record_outcomes(&data, &backups, vec![refused(ALPHA)], NOW);
    assert_eq!(back, vec![refused(ALPHA)]);
    assert!(data.join("waiting").join("local.json").is_file());
    assert_eq!(
        LocalItems::new(&data).load().unwrap(),
        vec![item(&backups, ALPHA)]
    );
}

#[test]
fn a_written_outcome_clears_that_repo_only() {
    let (data, backups) = (scratch("written"), scratch("written-backups"));
    let local = LocalItems::new(&data);
    local.add(item(&backups, ALPHA)).unwrap();
    local.add(item(&backups, BETA)).unwrap();
    let back = record_outcomes(&data, &backups, vec![written(ALPHA)], NOW);
    assert_eq!(back, vec![written(ALPHA)]);
    assert_eq!(local.load().unwrap(), vec![item(&backups, BETA)]);
}

#[test]
fn a_failed_backup_is_passed_back_and_the_others_are_still_recorded() {
    let (data, backups) = (scratch("failed"), scratch("failed-backups"));
    let local = LocalItems::new(&data);
    local.add(item(&backups, BETA)).unwrap();
    let outcomes = vec![refused(ALPHA), failed(BETA), refused(GAMMA)];
    let back = record_outcomes(&data, &backups, outcomes.clone(), NOW);
    assert_eq!(back, outcomes);
    assert_eq!(
        local.load().unwrap(),
        vec![
            item(&backups, BETA),
            item(&backups, ALPHA),
            item(&backups, GAMMA)
        ]
    );
}

#[test]
fn a_repo_that_cannot_be_recorded_gets_that_error() {
    let (data, backups) = (scratch("unrecorded"), scratch("unrecorded-backups"));
    // A file where the `waiting` folder belongs: nothing can be written.
    std::fs::write(data.join("waiting"), "").unwrap();
    let back = record_outcomes(&data, &backups, vec![refused(ALPHA), failed(BETA)], NOW);
    assert_eq!(back[0].0, ALPHA);
    assert!(back[0].1.is_err(), "{:?}", back[0].1);
    assert_eq!(back[1], failed(BETA));
}

#[test]
fn backup_all_recorded_needs_the_backups_folder() {
    let data = scratch("unset");
    let repos = [ALPHA.to_string()];
    assert_eq!(
        backup_all_recorded(&Settings::default(), &data, &repos, NOW),
        Err(CoreError::MissingPath("nextcloud_backups"))
    );
}

#[test]
fn the_window_and_the_cli_run_the_recorded_backup() {
    for source in [
        include_str!("../../../app/src-tauri/src/main.rs"),
        include_str!("../../cli/src/autopilot.rs"),
    ] {
        assert!(source.contains("backup_run::backup_all_recorded("));
        assert!(!source.contains("backup::backup_all("));
    }
}
