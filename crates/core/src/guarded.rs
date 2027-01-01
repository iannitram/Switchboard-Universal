//! CORE-3: the guarded-write sequence a face runs, in two calls: `resolve` the repo, then `ask`
//! the guard (`rules::guard`), which merges or files the request in Waiting on you.
//!
//! A face implements `GuardedWrites` and words what comes back; every rule is here. `resolve`
//! leaves a merge alone (the merge resolves the repo itself). For an archive or a restore a bare
//! name becomes the one `owner/name` it names among the stored snapshots; a name that matches
//! two owners is refused, as is a snapshot that does not read and could be that repo (another
//! repo's does not stop it). Errors are `CoreError`; an adapter that does not know a folder
//! answers `CoreError::MissingPath` with `DATA_FOLDER` or `CONFIG_FOLDER`. Nothing here escapes
//! text for a terminal: that is the face's.

use crate::clock::UnixSeconds;
use crate::confirm::{self, Done};
use crate::github::snapshot::{RepoSnapshot, SnapshotStore};
use crate::rules::{self, Caller, GuardedAction, Verdict};
use crate::settings::Settings;
use crate::waiting::{guarded_item, Item, LocalItems};
use crate::CoreError;
use std::path::Path;

/// The name of the app data folder in `CoreError::MissingPath`.
pub const DATA_FOLDER: &str = "the app data folder";

/// The name of the app config folder in `CoreError::MissingPath`.
pub const CONFIG_FOLDER: &str = "the app config folder";

/// The writes a guarded command can reach; the faces' adapters and the test fakes implement it.
pub trait GuardedWrites {
    /// GH-5's merge of `repo#pr`. `repo` is as the caller typed it; the adapter resolves it.
    fn merge(&self, repo: &str, pr: u64) -> Result<(), CoreError>;

    /// Add one Waiting on you item; asking twice keeps the first.
    fn file(&self, item: Item) -> Result<(), CoreError>;

    /// The one `owner/name` that `repo` names among the repos Switchboard knows; `Ok(None)` when
    /// none.
    fn full_repo(&self, repo: &str) -> Result<Option<String>, CoreError>;

    /// One line for each request dropped. The default has no Waiting on you list and refuses.
    fn drop_requests(
        &self,
        _action: &GuardedAction,
        _caller: &Caller,
    ) -> Result<Vec<String>, CoreError> {
        Err(no_waiting_list())
    }

    /// The plain lines of what was done. The default has no Waiting on you list and refuses.
    fn confirm_restore_new(
        &self,
        _typed: &str,
        _into: &str,
        _caller: &Caller,
    ) -> Result<Vec<String>, CoreError> {
        Err(no_waiting_list())
    }
}

/// The refusal of the `GuardedWrites` defaults.
fn no_waiting_list() -> CoreError {
    CoreError::Refused("no Waiting on you list here".to_string())
}

/// Whether `repo` names one of `known` (each `owner/name`): the whole `owner/name`, or, when
/// `repo` has no `/`, the name part.
pub fn repo_known(repo: &str, known: &[String]) -> bool {
    known
        .iter()
        .any(|full| full == repo || (!repo.contains('/') && full.rsplit('/').next() == Some(repo)))
}

/// The one `owner/name` of `known` that `repo` names: the whole `owner/name`, or, when `repo`
/// has no `/`, the only one whose name part it is. `Ok(None)` when none does; `Refused`, naming
/// the matches, when a bare name matches more than one owner.
pub fn resolve_repo<'a>(
    repo: &str,
    known: impl IntoIterator<Item = &'a str>,
) -> Result<Option<&'a str>, CoreError> {
    let known: Vec<&'a str> = known.into_iter().collect();
    if let Some(full) = known.iter().find(|full| **full == repo) {
        return Ok(Some(full));
    }
    if repo.contains('/') {
        return Ok(None);
    }
    let mut matches: Vec<&'a str> = known
        .into_iter()
        .filter(|full| full.contains('/') && full.rsplit('/').next() == Some(repo))
        .collect();
    matches.sort_unstable();
    matches.dedup();
    match matches.as_slice() {
        [] => Ok(None),
        [one] => Ok(Some(one)),
        many => Err(CoreError::Refused(format!(
            "{repo} matches {}; name it as <owner>/{repo}",
            many.join(" and ")
        ))),
    }
}

/// The stored snapshots for a write on `repo`. A snapshot file that does not read and could be
/// `repo` is `Refused`, so a write never works from a view missing the repo it names, nor picks
/// another owner's repo of the same name.
pub fn snapshots_for(store: &SnapshotStore, repo: &str) -> Result<Vec<RepoSnapshot>, CoreError> {
    let (snaps, bad) = store.load_each()?;
    match bad
        .iter()
        .find(|file| repo_known(repo, std::slice::from_ref(&file.repo)))
    {
        Some(file) => Err(CoreError::Refused(format!(
            "{}; run switchboard refresh",
            file.error
        ))),
        None => Ok(snaps),
    }
}

/// `repo` resolved against the snapshots stored in the app data folder.
pub fn full_repo(data_dir: &Path, repo: &str) -> Result<Option<String>, CoreError> {
    let snaps = snapshots_for(&SnapshotStore::new(data_dir), repo)?;
    resolve_repo(repo, snaps.iter().map(|snap| snap.repo.as_str()))
        .map(|full| full.map(str::to_string))
}

/// Add one Waiting on you item to the local items; asking twice keeps the first.
pub fn file(data_dir: &Path, item: Item) -> Result<(), CoreError> {
    LocalItems::new(data_dir).add_new(item).map(|_| ())
}

/// Confirm the waiting request to restore over `typed` (an `owner/name`, as typed) by restoring
/// into the new private repo `into`. `Refused` when no such request waits.
pub fn confirm_restore_new(
    settings: &Settings,
    data_dir: &Path,
    typed: &str,
    into: &str,
    caller: &Caller,
) -> Result<Done, CoreError> {
    let action = GuardedAction::RestoreOverLive {
        repo: typed.to_string(),
    };
    let Some(text) = confirm::request_text_for(data_dir, &action)? else {
        return Err(CoreError::Refused(format!(
            "restore over {typed}: no such request is waiting on you; nothing was changed"
        )));
    };
    confirm::confirm_into(settings, data_dir, &text, typed, Some(into), caller)
}

/// What `action` asks, in the guard's words.
pub fn request_text(action: &GuardedAction) -> String {
    match action {
        GuardedAction::Merge { repo, pr } => format!("merge {repo}#{pr}"),
        GuardedAction::DeleteRepo { repo } => format!("archive {repo}"),
        GuardedAction::RestoreOverLive { repo } => format!("restore over {repo}"),
    }
}

/// The first of the two calls: `action` with its repo named in full. A merge comes back
/// unchanged. An archive or a restore of a repo `writes` does not know is `Ok(None)`, unless
/// `as_written` (a drop of a repo Switchboard no longer knows) and the repo is an `owner/name`:
/// then it comes back as typed.
pub fn resolve(
    action: GuardedAction,
    as_written: bool,
    writes: &dyn GuardedWrites,
) -> Result<Option<GuardedAction>, CoreError> {
    let mut action = action;
    match &mut action {
        GuardedAction::Merge { .. } => {}
        GuardedAction::DeleteRepo { repo } | GuardedAction::RestoreOverLive { repo } => {
            match writes.full_repo(repo)? {
                Some(full) => *repo = full,
                None if as_written && repo.contains('/') => {}
                None => return Ok(None),
            }
        }
    }
    Ok(Some(action))
}

/// What `ask` did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Asked {
    /// The merge ran.
    Merged,
    /// The request is not to be run from here and was sent to Waiting on you.
    Waiting {
        /// The guard's refusal text.
        refusal: String,
        /// Whether the item was filed; the face still refuses when it was not.
        filed: Result<(), CoreError>,
    },
}

/// The second of the two calls: ask `rules::guard`, then merge, or file the request in Waiting
/// on you. `from` is the face's own words (`the CLI`, `MCP`), kept in the item's text.
pub fn ask(
    caller: &Caller,
    action: &GuardedAction,
    from: &str,
    now: UnixSeconds,
    writes: &dyn GuardedWrites,
) -> Result<Asked, CoreError> {
    match rules::guard(caller, action) {
        Verdict::Refuse(text) => Err(CoreError::Refused(text)),
        Verdict::Allow => match action {
            GuardedAction::Merge { repo, pr } => {
                writes.merge(repo, *pr)?;
                Ok(Asked::Merged)
            }
            _ => Err(CoreError::Refused(format!(
                "{}: needs a confirm in the app",
                request_text(action)
            ))),
        },
        Verdict::ToWaiting(refusal) => {
            let text = format!("I was asked from {from} to {}", request_text(action));
            let filed = writes.file(guarded_item(action, &text, now));
            Ok(Asked::Waiting { refusal, filed })
        }
    }
}
