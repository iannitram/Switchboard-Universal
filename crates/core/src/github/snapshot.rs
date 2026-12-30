//! GH-1: the snapshot, the cached GitHub read. One JSON file per repo in the app's data
//! folder. Every view after `github` reads only the snapshot.
//!
//! Every write holds the file's lock (`lock::FileLock`): `save` replaces a repo's snapshot and
//! `change` reads, changes and writes it under one hold, so a save from another process cannot
//! land between the two. Reads take no lock: each file is written whole.

use crate::clock::UnixSeconds;
use crate::lock::FileLock;
use crate::CoreError;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// How long a write waits for another writer of the same snapshot file. A write under the lock
/// is one small file read and written, so a longer wait means a run died holding it.
pub const SNAPSHOT_LOCK_WAIT: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct RepoSnapshot {
    /// `owner/name`.
    pub repo: String,
    /// When this read finished.
    pub read_at: UnixSeconds,
    /// The REST ETag GH-2 sends next time.
    pub etag: Option<String>,
    pub archived: bool,
    pub issues: Vec<Issue>,
    pub pulls: Vec<PullRequest>,
    pub milestones: Vec<Milestone>,
    pub labels: Vec<String>,
    /// ROADMAP.md on the default branch, if any.
    pub roadmap_md: Option<String>,
    /// docs/code-map.md on the default branch, if any.
    pub code_map_md: Option<String>,
    /// The lists this read cut short at its cap, out of `issues`, `labels`, `milestones` and
    /// `pulls`, in that order. For `issues` and `pulls`, a list is named only when an open one
    /// was left out. Empty for a whole read and for a snapshot stored before the field.
    #[serde(default)]
    pub partial: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Issue {
    pub number: u64,
    pub title: String,
    /// `open` or `closed`.
    pub state: String,
    pub labels: Vec<String>,
    pub milestone: Option<String>,
    pub body: String,
    /// Closed by a merged PR (BAK-2 tells these from closes no PR made).
    pub closed_by_pr: Option<u64>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PullRequest {
    pub number: u64,
    pub title: String,
    /// `open`, `closed` or `merged`.
    pub state: String,
    pub head_sha: String,
    pub head_ref: String,
    pub labels: Vec<String>,
    /// Issues it closes (`Closes #N`).
    pub closes: Vec<u64>,
    /// Every R25 verdict comment, oldest first.
    pub verdicts: Vec<ReviewVerdict>,
    /// The combined check state on the head: `success`, `failure`, `pending` or `none`.
    pub ci_on_head: String,
    /// A draft PR (#432: the merge pass skips it). Snapshots written before have none: false.
    #[serde(default)]
    pub draft: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewVerdict {
    /// `PASS` or `FAIL`.
    pub verdict: String,
    /// The head sha the verdict names.
    pub sha: String,
    /// True when the FAIL carried no fix (a design question or a decision of mine).
    pub needs_me: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Milestone {
    pub title: String,
    pub open_issues: u64,
    pub closed_issues: u64,
}

/// The snapshot store: `<data>/snapshot/<owner>__<name>.json`.
pub struct SnapshotStore {
    dir: PathBuf,
}

impl SnapshotStore {
    pub fn new(data_dir: &Path) -> Self {
        SnapshotStore {
            dir: data_dir.join("snapshot"),
        }
    }

    /// The app data folder the store was made over: the parent of its `snapshot` folder.
    pub fn data_dir(&self) -> Option<&Path> {
        self.dir.parent()
    }

    /// The file for `owner/name`: `<dir>/<owner>__<name>.json`.
    pub fn path_for(&self, repo: &str) -> PathBuf {
        self.dir.join(format!("{}.json", repo.replace('/', "__")))
    }

    /// Write one repo's snapshot, replacing the old one, under the file's lock: to a temp file
    /// of this save's own, then renamed over it (`state_file::save`, #431), so two processes
    /// saving one repo's snapshot at once never share a temp file. The last save wins; each is
    /// a whole read.
    pub fn save(&self, snap: &RepoSnapshot) -> Result<(), CoreError> {
        let path = self.path_for(&snap.repo);
        // The lock file sits beside the snapshot, so its folder is made first.
        std::fs::create_dir_all(&self.dir)
            .map_err(|e| CoreError::Io(format!("{}: {e}", path.display())))?;
        let _lock = FileLock::take(&path, SNAPSHOT_LOCK_WAIT)?;
        crate::state_file::save(&path, snap)
    }

    /// Change the snapshot that is in `repo`'s file now, under the file's lock
    /// (`state_file::change`): `f` changes it and says whether it did, and only then is it
    /// written back. True when it was written. A repo with no snapshot: `f` is not called,
    /// nothing is written and the answer is false. A file that does not read is the error
    /// `load` gives.
    pub fn change(
        &self,
        repo: &str,
        f: impl FnOnce(&mut RepoSnapshot) -> bool,
    ) -> Result<bool, CoreError> {
        crate::state_file::change(
            &self.path_for(repo),
            SNAPSHOT_LOCK_WAIT,
            None,
            |saved: &mut Saved| {
                let changed = saved.0.as_mut().is_some_and(f);
                Ok((changed, changed))
            },
        )
    }

    /// Read one repo's snapshot; `Ok(None)` when there is none yet.
    pub fn load(&self, repo: &str) -> Result<Option<RepoSnapshot>, CoreError> {
        read_one(&self.path_for(repo))
    }

    /// Every stored snapshot that reads, sorted by repo name. A file that does not read is
    /// skipped (`load_each` names it), so one bad file hides no other repo (#350). With a list I
    /// picked, a repo off the list is left out and its file stays on disk.
    pub fn load_all(&self) -> Result<Vec<RepoSnapshot>, CoreError> {
        self.load_each().map(|(snaps, _)| snaps)
    }

    /// Every stored snapshot that reads, sorted by repo name, and every file that does not,
    /// sorted by path. Only a snapshot folder that cannot be listed is an error; a missing one
    /// is no snapshots. With a list I picked, a repo off the list is left out and its file stays
    /// on disk.
    pub fn load_each(&self) -> Result<(Vec<RepoSnapshot>, Vec<Unreadable>), CoreError> {
        let entries = match std::fs::read_dir(&self.dir) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Ok((Vec::new(), Vec::new()))
            }
            Err(e) => return Err(CoreError::Io(format!("{}: {e}", self.dir.display()))),
        };
        let mut snaps = Vec::new();
        let mut unreadable = Vec::new();
        for entry in entries {
            let entry = entry.map_err(|e| CoreError::Io(format!("{}: {e}", self.dir.display())))?;
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
                continue;
            }
            match read_one(&path) {
                Ok(Some(snap)) => snaps.push(snap),
                Ok(None) => {}
                Err(e) => unreadable.push(Unreadable {
                    repo: repo_of(&path),
                    error: e.to_string(),
                    path,
                }),
            }
        }
        if let Some(order) = self.data_dir().and_then(crate::sky::priority::watched) {
            snaps.retain(|snap| order.contains(&snap.repo));
            unreadable.retain(|bad| order.contains(&bad.repo));
        }
        snaps.sort_by(|a, b| a.repo.cmp(&b.repo));
        unreadable.sort_by(|a, b| a.path.cmp(&b.path));
        Ok((snaps, unreadable))
    }
}

/// A snapshot file that does not read (#350): the repo its name gives, the file, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unreadable {
    /// `owner/name`, from the file name `<owner>__<name>.json`.
    pub repo: String,
    pub path: PathBuf,
    /// The read or parse error, naming the file.
    pub error: String,
}

/// `owner/name` from `<dir>/<owner>__<name>.json` (an owner has no `_`, so the first `__` is
/// the `/`).
fn repo_of(path: &Path) -> String {
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    stem.replacen("__", "/", 1)
}

/// What `state_file` reads and writes for this store. No file is `Saved(None)`: no snapshot
/// yet. A file must hold a whole `RepoSnapshot`; one holding only `null` is a parse error.
#[derive(Default)]
struct Saved(Option<RepoSnapshot>);

impl<'de> Deserialize<'de> for Saved {
    fn deserialize<D: serde::Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        RepoSnapshot::deserialize(from).map(|snap| Saved(Some(snap)))
    }
}

/// The file holds the snapshot itself. `change` writes only a `Saved` that holds one.
impl Serialize for Saved {
    fn serialize<S: serde::Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        self.0.serialize(to)
    }
}

fn read_one(path: &Path) -> Result<Option<RepoSnapshot>, CoreError> {
    crate::state_file::load::<Saved>(path).map(|saved| saved.0)
}

/// The snapshot's age in whole minutes at `now` (each view shows it).
pub fn age_minutes(snap: &RepoSnapshot, now: UnixSeconds) -> i64 {
    (now - snap.read_at).max(0) / 60
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch() -> PathBuf {
        std::env::temp_dir().join(format!("sb-543-{}", crate::lock::run_tag()))
    }

    #[test]
    fn a_saved_snapshot_ends_in_a_newline_and_reads_back() {
        let dir = scratch();
        let store = SnapshotStore::new(&dir);
        let snap = RepoSnapshot {
            repo: "owner/demo".into(),
            ..Default::default()
        };
        store.save(&snap).unwrap();
        let text = std::fs::read_to_string(store.path_for("owner/demo")).unwrap();
        assert!(text.ends_with("}\n"), "{text}");
        assert_eq!(store.load("owner/demo").unwrap(), Some(snap));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_file_holding_null_is_a_parse_error_and_is_named() {
        let dir = scratch();
        let store = SnapshotStore::new(&dir);
        std::fs::create_dir_all(dir.join("snapshot")).unwrap();
        let file = store.path_for("owner/demo");
        std::fs::write(&file, "null").unwrap();
        match store.load("owner/demo") {
            Err(CoreError::Parse(text)) => {
                assert!(text.contains(&file.display().to_string()), "{text}")
            }
            other => panic!("not a parse error: {other:?}"),
        }
        let (snaps, unreadable) = store.load_each().unwrap();
        assert!(snaps.is_empty());
        assert_eq!(unreadable.len(), 1);
        assert_eq!(unreadable[0].repo, "owner/demo");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_change_of_a_repo_with_no_snapshot_calls_and_writes_nothing() {
        let dir = scratch();
        let store = SnapshotStore::new(&dir);
        let wrote = store.change("owner/demo", |_| panic!("called")).unwrap();
        assert!(!wrote);
        let file = store.path_for("owner/demo");
        assert!(!file.exists());
        assert_eq!(std::fs::read_dir(dir.join("snapshot")).unwrap().count(), 0);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_change_writes_only_when_the_closure_says_so() {
        let dir = scratch();
        let store = SnapshotStore::new(&dir);
        let snap = RepoSnapshot {
            repo: "owner/demo".into(),
            read_at: 1,
            ..Default::default()
        };
        store.save(&snap).unwrap();
        let file = store.path_for("owner/demo");
        // Not the store's own layout, so a write would show.
        let bytes = serde_json::to_string(&snap).unwrap();
        std::fs::write(&file, &bytes).unwrap();
        let wrote = store.change("owner/demo", |s| {
            s.read_at = 2;
            false
        });
        assert!(!wrote.unwrap());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), bytes);
        let wrote = store.change("owner/demo", |s| {
            s.read_at = 2;
            true
        });
        assert!(wrote.unwrap());
        assert_eq!(store.load("owner/demo").unwrap().unwrap().read_at, 2);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_change_of_a_file_holding_null_is_a_parse_error() {
        let dir = scratch();
        let store = SnapshotStore::new(&dir);
        std::fs::create_dir_all(dir.join("snapshot")).unwrap();
        let file = store.path_for("owner/demo");
        std::fs::write(&file, "null").unwrap();
        match store.change("owner/demo", |_| panic!("called")) {
            Err(CoreError::Parse(text)) => {
                assert!(text.contains(&file.display().to_string()), "{text}")
            }
            other => panic!("not a parse error: {other:?}"),
        }
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "null");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
