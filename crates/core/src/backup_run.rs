//! BAK-W: back up one repo or every repo from the app (the Sky's buttons, through the
//! `backup_repo` and `backup_all` commands) and from the CLI. The app's `run_one` and
//! `run_all` run `backup::backup_repo` / `backup::backup_all`; the CLI's `backup` command runs
//! `backup::backup_repo` once per repo. Both pass each outcome to `record`, which answers its
//! `BackupRow`: a refused backup adds its Waiting on you item (BAK-2) and a written one clears
//! it. "All" is every repo in the snapshot store (`repos`), each into its
//! `folder`. In `run_all` a repo whose backup failed is a row with outcome `failed`
//! (`failed_row`).
//! AUTO-5: the weekly backup, the window's and the CLI's, is `backup_all_recorded`, which
//! records each outcome the same way (`record_outcomes`).

use crate::backup::{self, BackupOutcome, Manifest, RepoBackup};
use crate::clock::UnixSeconds;
use crate::github::snapshot::SnapshotStore;
use crate::settings::Settings;
use crate::waiting::{refused_backup_item, LocalItems, Source};
use crate::CoreError;
use serde::Serialize;
use std::path::{Path, PathBuf};

/// One backup's outcome as the face reads it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BackupRow {
    pub repo: String,               // owner/name
    pub outcome: String,            // "written" | "refused" | "failed"
    pub folder: String,             // folder(backups, repo).display().to_string()
    pub manifest: Option<Manifest>, // Some when written
    pub reason: Option<String>,     // Some when refused or failed
}

/// BAK-1: `<NextCloud backups>/github/<owner>/<name>`, one `join` per part.
pub fn folder(backups: &Path, repo: &str) -> PathBuf {
    repo.split('/')
        .fold(backups.join("github"), |dir, part| dir.join(part))
}

/// "Back up all" covers every repo in the snapshot store (GH-1), by name.
pub fn repos(data_dir: &Path) -> Result<Vec<String>, CoreError> {
    let names: Vec<String> = SnapshotStore::new(data_dir)
        .load_all()?
        .into_iter()
        .map(|snap| snap.repo)
        .collect();
    if names.is_empty() {
        return Err(CoreError::GitHub("no snapshot yet".to_string()));
    }
    Ok(names)
}

/// The row for one outcome. A written backup clears that repo's refused item (WAIT-3); a
/// refused one adds or replaces it (BAK-2).
pub fn record(
    data_dir: &Path,
    backups: &Path,
    repo: &str,
    outcome: &BackupOutcome,
    now: UnixSeconds,
) -> Result<BackupRow, CoreError> {
    let dir = folder(backups, repo);
    let local = LocalItems::new(data_dir);
    let (name, manifest, reason) = match outcome {
        BackupOutcome::Written(manifest) => {
            local.remove(&Source::RefusedBackup {
                repo: repo.to_string(),
            })?;
            ("written", Some(manifest.clone()), None)
        }
        BackupOutcome::Refused(reason) => {
            local.add(refused_backup_item(repo, reason, &dir, now))?;
            ("refused", None, Some(reason.clone()))
        }
    };
    Ok(BackupRow {
        repo: repo.to_string(),
        outcome: name.to_string(),
        folder: dir.display().to_string(),
        manifest,
        reason,
    })
}

/// The row for a repo whose backup failed: the other repos were still tried (BAK-1), and the
/// last backup of this one was kept.
pub fn failed_row(backups: &Path, repo: &str, error: &CoreError) -> BackupRow {
    BackupRow {
        repo: repo.to_string(),
        outcome: "failed".to_string(),
        folder: folder(backups, repo).display().to_string(),
        manifest: None,
        reason: Some(error.to_string()),
    }
}

/// The NextCloud backups folder, or the setting's error when it is unset or empty.
fn backups_folder(settings: &Settings) -> Result<&Path, CoreError> {
    match settings.nextcloud_backups.as_deref() {
        Some(path) if !path.as_os_str().is_empty() => Ok(path),
        _ => Err(CoreError::MissingPath("nextcloud_backups")),
    }
}

/// BAK-2, AUTO-5 (#585): records each repo that was backed up, or refused, and passes the list
/// back. A repo whose outcome cannot be recorded gets `CoreError::Io` that says the backup was
/// written, or refused and why, and that the record in Waiting on you failed with the record's
/// error. An error that came in is passed back as it came and touches no item. The other repos
/// are still recorded.
pub fn record_outcomes(
    data_dir: &Path,
    backups: &Path,
    outcomes: Vec<RepoBackup>,
    now: UnixSeconds,
) -> Vec<RepoBackup> {
    outcomes
        .into_iter()
        .map(|(repo, outcome)| {
            let outcome = outcome.and_then(|outcome| {
                match record(data_dir, backups, &repo, &outcome, now) {
                    Ok(_) => Ok(outcome),
                    Err(e) => Err(CoreError::Io(match &outcome {
                        BackupOutcome::Written(_) => format!(
                            "{repo}: the backup was written, but it could not be recorded in Waiting on you: {e}"
                        ),
                        BackupOutcome::Refused(why) => format!(
                            "{repo}: the backup was refused ({why}), and that could not be recorded in Waiting on you: {e}"
                        ),
                    })),
                }
            });
            (repo, outcome)
        })
        .collect()
}

/// AUTO-5: `backup::backup_all`, then `record_outcomes`: the weekly backup.
pub fn backup_all_recorded(
    settings: &Settings,
    data_dir: &Path,
    repos: &[String],
    now: UnixSeconds,
) -> Result<Vec<RepoBackup>, CoreError> {
    let outcomes = backup::backup_all(settings, repos)?;
    let backups = backups_folder(settings)?;
    Ok(record_outcomes(data_dir, backups, outcomes, now))
}

/// BAK-1, BAK-2: back up one repo and record its row.
pub fn run_one(
    settings: &Settings,
    data_dir: &Path,
    repo: &str,
    now: UnixSeconds,
) -> Result<BackupRow, CoreError> {
    let backups = backups_folder(settings)?;
    let outcome = backup::backup_repo(settings, repo)?;
    record(data_dir, backups, repo, &outcome, now)
}

/// BAK-1, BAK-2: back up every repo in the snapshot store and record one row per repo.
pub fn run_all(
    settings: &Settings,
    data_dir: &Path,
    now: UnixSeconds,
) -> Result<Vec<BackupRow>, CoreError> {
    let backups = backups_folder(settings)?;
    let names = repos(data_dir)?;
    backup::backup_all(settings, &names)?
        .iter()
        .map(|(repo, outcome)| match outcome {
            Ok(outcome) => record(data_dir, backups, repo, outcome, now),
            Err(e) => Ok(failed_row(backups, repo, e)),
        })
        .collect()
}
