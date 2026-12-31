//! `fleet-state-lease-tx` (#401): general Git object-tree lease transactions on `fleet-state`.
//!
//! Fetches the remote branch into a private per-attempt bare repository, checks every edit
//! against base commit `B`'s tree (rejecting existing paths on `CreateExclusive`, ancestor file
//! blobs, directory tree collisions, and mismatched `DeleteIfPresent` bytes), builds a
//! single-parent commit `C` with an embedded `SB-Lease-Token:` trailer, and publishes with
//! `git push --porcelain --force-with-lease=refs/heads/<branch>:<B>`. Lost push replies are
//! reconciled by scanning for the transaction token before reporting a conflict.

use std::collections::BTreeSet;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::Duration;

use crate::error::CoreError;
use crate::lock::run_tag;

/// Default branch carrying shared fleet state files.
pub const FLEET_STATE_BRANCH: &str = "fleet-state";

/// Default bounded retries when a concurrent writer advances the branch first.
pub const DEFAULT_LEASE_ATTEMPTS: u32 = 8;

const BASE_REF: &str = "refs/sb-lease/base";
const TRAILER_KEY: &str = "SB-Lease-Token:";

/// One file operation within an atomic `fleet-state` tree transaction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TreeEdit {
    /// Create `path` only if it does not exist in base `B` and has no file/tree collision.
    CreateExclusive { path: String, content: Vec<u8> },
    /// Create or replace `path`, failing if an ancestor is a blob or `path` is a directory tree.
    Upsert { path: String, content: Vec<u8> },
    /// Delete `path`. When `expected` is `Some(bytes)`, refuse if missing or content differs.
    DeleteIfPresent {
        path: String,
        expected: Option<Vec<u8>>,
    },
}

impl TreeEdit {
    fn path(&self) -> &str {
        match self {
            TreeEdit::CreateExclusive { path, .. }
            | TreeEdit::Upsert { path, .. }
            | TreeEdit::DeleteIfPresent { path, .. } => path,
        }
    }
}

/// Outcome of a `LeaseStore::transact` call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LeaseOutcome {
    /// The commit landed on top of `base_sha` via fast-forward lease push.
    Committed {
        base_sha: String,
        commit_sha: String,
        attempts: u32,
    },
    /// A previous push reply was lost, and the commit carrying this token is already on the branch.
    Reconciled { commit_sha: String, attempts: u32 },
    /// Precondition failed against the current remote tree.
    Conflict { path: String, reason: String },
}

/// Remote Git repository and branch supporting atomic lease transactions.
#[derive(Debug, Clone)]
pub struct LeaseStore {
    pub remote: String,
    pub branch: String,
    pub scratch: PathBuf,
    pub max_attempts: u32,
}

impl LeaseStore {
    pub fn fleet_state(remote: impl Into<String>, scratch: PathBuf) -> Self {
        Self {
            remote: remote.into(),
            branch: FLEET_STATE_BRANCH.to_string(),
            scratch,
            max_attempts: DEFAULT_LEASE_ATTEMPTS,
        }
    }

    /// Read a single file from the remote branch head, returning `Some((head_sha, bytes))`.
    pub fn read_file(&self, path: &str) -> Result<Option<(String, Vec<u8>)>, CoreError> {
        validate_path(path)?;
        let (attempt, base) = self.begin()?;
        let spec = format!("{base}:{path}");
        if !matches!(attempt.entry_kind(&base, path)?, TreeEntry::Blob) {
            return Ok(None);
        }
        let bytes = attempt.git_bytes(&["cat-file", "-p", &spec], None, &[])?;
        Ok(Some((base, bytes)))
    }

    /// Atomically apply `edits` as a single-parent commit pushed with `--force-with-lease`.
    pub fn transact(
        &self,
        edits: &[TreeEdit],
        message: &str,
        tx_token: Option<&str>,
    ) -> Result<LeaseOutcome, CoreError> {
        validate_edits(edits)?;
        let token = tx_token
            .filter(|t| !t.trim().is_empty())
            .map(str::to_string)
            .unwrap_or_else(run_tag);
        let max_attempts = self.max_attempts.max(1);
        let full_message = format!("{}\n\n{TRAILER_KEY} {token}", message.trim_end());

        for attempt_idx in 0..max_attempts {
            let attempt_no = attempt_idx + 1;
            let (attempt, base) = self.begin()?;

            if let Some(commit_sha) = attempt.find_token_commit(&base, &token)? {
                return Ok(LeaseOutcome::Reconciled {
                    commit_sha,
                    attempts: attempt_no,
                });
            }

            if let Some(conflict) = check_preconditions(&attempt, &base, edits)? {
                return Ok(conflict);
            }

            if let Some(commit_sha) = self.publish(&attempt, &base, edits, &full_message)? {
                return Ok(LeaseOutcome::Committed {
                    base_sha: base,
                    commit_sha,
                    attempts: attempt_no,
                });
            }

            if attempt_idx + 1 < max_attempts {
                std::thread::sleep(Duration::from_millis(20 * u64::from(attempt_no)));
            }
        }

        // Lost reply check after the final attempt.
        let (attempt, base) = self.begin()?;
        if let Some(commit_sha) = attempt.find_token_commit(&base, &token)? {
            return Ok(LeaseOutcome::Reconciled {
                commit_sha,
                attempts: max_attempts,
            });
        }

        Err(CoreError::Io(format!(
            "lease transaction on {}: branch kept moving after {max_attempts} attempts",
            self.branch
        )))
    }

    fn begin(&self) -> Result<(Attempt, String), CoreError> {
        let dir = self.scratch.join(format!("lease-{}", run_tag()));
        std::fs::create_dir_all(&dir)
            .map_err(|e| CoreError::Io(format!("{}: {e}", dir.display())))?;
        let attempt = Attempt { dir };
        attempt.git(&["init", "--bare", "--quiet"], None, &[])?;
        let spec = format!("+refs/heads/{}:{BASE_REF}", self.branch);
        attempt.git(
            &["fetch", "--quiet", "--no-tags", &self.remote, &spec],
            None,
            &[],
        )?;
        let base = attempt
            .git(&["rev-parse", BASE_REF], None, &[])?
            .trim()
            .to_string();
        Ok((attempt, base))
    }

    fn publish(
        &self,
        attempt: &Attempt,
        base: &str,
        edits: &[TreeEdit],
        message: &str,
    ) -> Result<Option<String>, CoreError> {
        let index = attempt.dir.join("index");
        let index_str = index
            .to_str()
            .ok_or_else(|| CoreError::Io("non-UTF-8 index path".into()))?;
        let env = [("GIT_INDEX_FILE", index_str)];
        attempt.git(&["read-tree", base], None, &env)?;

        for edit in edits {
            match edit {
                TreeEdit::CreateExclusive { path, content }
                | TreeEdit::Upsert { path, content } => {
                    let blob =
                        attempt.git_bytes(&["hash-object", "-w", "--stdin"], Some(content), &[])?;
                    let blob_sha = String::from_utf8_lossy(&blob).trim().to_string();
                    let entry = format!("100644,{blob_sha},{path}");
                    attempt.git(
                        &["update-index", "--add", "--cacheinfo", &entry],
                        None,
                        &env,
                    )?;
                }
                TreeEdit::DeleteIfPresent { path, .. } => {
                    if attempt.entry_kind(base, path)? == TreeEntry::Blob {
                        let entry = format!("0 {}\t{path}\n", "0".repeat(40));
                        attempt.git(
                            &["update-index", "--index-info"],
                            Some(entry.as_bytes()),
                            &env,
                        )?;
                    }
                }
            }
        }

        let tree = attempt.git(&["write-tree"], None, &env)?;
        let who = [
            ("GIT_AUTHOR_NAME", "switchboard"),
            ("GIT_AUTHOR_EMAIL", "switchboard@users.noreply.github.com"),
            ("GIT_COMMITTER_NAME", "switchboard"),
            (
                "GIT_COMMITTER_EMAIL",
                "switchboard@users.noreply.github.com",
            ),
        ];
        let commit = attempt
            .git(
                &["commit-tree", tree.trim(), "-p", base, "-m", message],
                None,
                &who,
            )?
            .trim()
            .to_string();

        let lease = format!("--force-with-lease=refs/heads/{}:{base}", self.branch);
        let refspec = format!("{commit}:refs/heads/{}", self.branch);
        let pushed = attempt.git(
            &["push", "--porcelain", &lease, &self.remote, &refspec],
            None,
            &[],
        );
        let ok = pushed.is_ok_and(|out| {
            out.lines()
                .any(|line| line.starts_with(' ') || line.starts_with('*'))
        });
        Ok(ok.then_some(commit))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TreeEntry {
    Missing,
    Blob,
    Tree,
}

struct Attempt {
    dir: PathBuf,
}

impl Drop for Attempt {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl Attempt {
    fn git(
        &self,
        args: &[&str],
        stdin: Option<&[u8]>,
        env: &[(&str, &str)],
    ) -> Result<String, CoreError> {
        let out = self.git_bytes(args, stdin, env)?;
        Ok(String::from_utf8_lossy(&out).into_owned())
    }

    fn git_bytes(
        &self,
        args: &[&str],
        stdin: Option<&[u8]>,
        env: &[(&str, &str)],
    ) -> Result<Vec<u8>, CoreError> {
        let mut cmd = Command::new("git");
        cmd.arg("-C").arg(&self.dir).args(args);
        cmd.env("GIT_DIR", &self.dir);
        for (k, v) in env {
            cmd.env(k, v);
        }
        cmd.stdin(if stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        });
        cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = cmd
            .spawn()
            .map_err(|e| CoreError::Io(format!("git: {e}")))?;
        if let (Some(bytes), Some(mut pipe)) = (stdin, child.stdin.take()) {
            pipe.write_all(bytes)
                .map_err(|e| CoreError::Io(format!("git: {e}")))?;
        }
        let out = child
            .wait_with_output()
            .map_err(|e| CoreError::Io(format!("git: {e}")))?;
        if out.status.success() {
            Ok(out.stdout)
        } else {
            Err(CoreError::Io(format!(
                "git {}: {}",
                args.first().copied().unwrap_or(""),
                String::from_utf8_lossy(&out.stderr).trim()
            )))
        }
    }

    fn entry_kind(&self, base: &str, path: &str) -> Result<TreeEntry, CoreError> {
        let out = self.git_bytes(&["ls-tree", "-z", base, "--", path], None, &[])?;
        if out.is_empty() {
            return Ok(TreeEntry::Missing);
        }
        let entry = String::from_utf8_lossy(&out);
        let first = entry.split('\0').next().unwrap_or("");
        let mut fields = first.split_whitespace();
        let mode = fields.next().unwrap_or("");
        let kind = fields.next().unwrap_or("");
        if mode == "040000" || kind == "tree" {
            Ok(TreeEntry::Tree)
        } else {
            Ok(TreeEntry::Blob)
        }
    }

    fn find_token_commit(&self, base: &str, token: &str) -> Result<Option<String>, CoreError> {
        let needle = format!("{TRAILER_KEY} {token}");
        let log = self.git(
            &["log", "-n", "128", "--format=%H%x00%B%x1e", base],
            None,
            &[],
        )?;
        for record in log.split('\x1e') {
            let trimmed = record.trim();
            if trimmed.is_empty() {
                continue;
            }
            if let Some((sha, body)) = trimmed.split_once('\0') {
                if body.lines().any(|line| line.trim() == needle) {
                    return Ok(Some(sha.trim().to_string()));
                }
            }
        }
        Ok(None)
    }
}

fn validate_path(path: &str) -> Result<(), CoreError> {
    if path.is_empty()
        || path.starts_with('/')
        || path.ends_with('/')
        || path.contains("//")
        || path.bytes().any(|b| b.is_ascii_control())
    {
        return Err(CoreError::Parse(format!(
            "invalid fleet-state path `{path}`"
        )));
    }
    for segment in path.split('/') {
        if segment.is_empty() || segment == "." || segment == ".." || segment == ".git" {
            return Err(CoreError::Parse(format!(
                "invalid fleet-state path `{path}`"
            )));
        }
    }
    Ok(())
}

fn validate_edits(edits: &[TreeEdit]) -> Result<(), CoreError> {
    if edits.is_empty() {
        return Err(CoreError::Parse(
            "lease transaction requires at least one edit".into(),
        ));
    }
    let mut seen = BTreeSet::new();
    let mut paths: Vec<&str> = Vec::with_capacity(edits.len());
    for edit in edits {
        let path = edit.path();
        validate_path(path)?;
        if !seen.insert(path) {
            return Err(CoreError::Parse(format!(
                "duplicate path `{path}` in lease transaction"
            )));
        }
        paths.push(path);
    }
    paths.sort_unstable();
    for pair in paths.windows(2) {
        let prefix = format!("{}/", pair[0]);
        if pair[1].starts_with(&prefix) {
            return Err(CoreError::Parse(format!(
                "overlapping paths `{}` and `{}` in lease transaction",
                pair[0], pair[1]
            )));
        }
    }
    Ok(())
}

fn check_ancestors(
    attempt: &Attempt,
    base: &str,
    path: &str,
) -> Result<Option<LeaseOutcome>, CoreError> {
    let parts: Vec<&str> = path.split('/').collect();
    if parts.len() <= 1 {
        return Ok(None);
    }
    let mut current = String::new();
    for part in &parts[..parts.len() - 1] {
        if !current.is_empty() {
            current.push('/');
        }
        current.push_str(part);
        if attempt.entry_kind(base, &current)? == TreeEntry::Blob {
            return Ok(Some(LeaseOutcome::Conflict {
                path: path.to_string(),
                reason: format!("ancestor `{current}` is a file"),
            }));
        }
    }
    Ok(None)
}

fn check_preconditions(
    attempt: &Attempt,
    base: &str,
    edits: &[TreeEdit],
) -> Result<Option<LeaseOutcome>, CoreError> {
    for edit in edits {
        let path = edit.path();
        if let Some(conflict) = check_ancestors(attempt, base, path)? {
            return Ok(Some(conflict));
        }
        let kind = attempt.entry_kind(base, path)?;
        match edit {
            TreeEdit::CreateExclusive { .. } => {
                if kind != TreeEntry::Missing {
                    return Ok(Some(LeaseOutcome::Conflict {
                        path: path.to_string(),
                        reason: match kind {
                            TreeEntry::Tree => "path is an existing directory".into(),
                            _ => "path already exists".into(),
                        },
                    }));
                }
            }
            TreeEdit::Upsert { .. } => {
                if kind == TreeEntry::Tree {
                    return Ok(Some(LeaseOutcome::Conflict {
                        path: path.to_string(),
                        reason: "path is an existing directory".into(),
                    }));
                }
            }
            TreeEdit::DeleteIfPresent { expected, .. } => {
                if kind == TreeEntry::Tree {
                    return Ok(Some(LeaseOutcome::Conflict {
                        path: path.to_string(),
                        reason: "path is an existing directory".into(),
                    }));
                }
                if let Some(want) = expected {
                    if kind == TreeEntry::Missing {
                        return Ok(Some(LeaseOutcome::Conflict {
                            path: path.to_string(),
                            reason: "path is missing".into(),
                        }));
                    }
                    let spec = format!("{base}:{path}");
                    let actual = attempt.git_bytes(&["cat-file", "-p", &spec], None, &[])?;
                    if actual != *want {
                        return Ok(Some(LeaseOutcome::Conflict {
                            path: path.to_string(),
                            reason: "content changed".into(),
                        }));
                    }
                }
            }
        }
    }
    Ok(None)
}
