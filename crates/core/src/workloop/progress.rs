//! Worktree stall guard (`docs/work-loop.md` §2 & §6 `progress`).
//!
//! Hashes the worktree deterministically in sorted relative-path order (skipping `.git`, `target`,
//! and `node_modules`) and persists the unchanged-turn streak atomically via `crate::state_file`.
//! Two turns that leave the worktree byte-identical trigger `ProgressVerdict::Stalled`.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::{state_file, CoreError};

/// Default cap on consecutive unchanged turns before stopping a star (`docs/work-loop.md` §2).
pub const MAX_UNCHANGED_TURNS: u32 = 2;

const SKIPPED_DIRS: &[&str] = &[".git", "target", "node_modules"];

/// Pure-Rust dual-seed 64-bit FNV-1a streaming hasher (128-bit digest) with file/byte totals.
struct Digest128 {
    h1: u64,
    h2: u64,
    files: u64,
    bytes: u64,
}

impl Digest128 {
    const PRIME_1: u64 = 0x0000_0100_0000_01b3;
    const PRIME_2: u64 = 0x9e37_79b9_7f4a_7c15;

    fn new() -> Self {
        Self {
            h1: 0xcbf2_9ce4_8422_2325,
            h2: 0x8422_2325_cbf2_9ce4,
            files: 0,
            bytes: 0,
        }
    }

    fn feed(&mut self, data: &[u8]) {
        for &b in data {
            self.h1 = (self.h1 ^ u64::from(b)).wrapping_mul(Self::PRIME_1);
            self.h2 = (self.h2 ^ u64::from(b))
                .rotate_left(7)
                .wrapping_mul(Self::PRIME_2);
        }
    }

    fn add_file(&mut self, rel_path: &str, content: &[u8]) {
        self.files += 1;
        self.bytes += content.len() as u64;
        self.feed(b"F\0");
        self.feed(rel_path.as_bytes());
        self.feed(b"\0");
        self.feed(&(content.len() as u64).to_le_bytes());
        self.feed(content);
        self.feed(b"\x01");
    }

    fn finish(self) -> String {
        format!(
            "{:016x}{:016x}-{}-{}",
            self.h1, self.h2, self.files, self.bytes
        )
    }
}

fn collect_files(
    root: &Path,
    dir: &Path,
    out: &mut Vec<(String, PathBuf)>,
) -> Result<(), CoreError> {
    let entries =
        std::fs::read_dir(dir).map_err(|e| CoreError::Io(format!("{}: {e}", dir.display())))?;
    for entry in entries {
        let entry = entry.map_err(|e| CoreError::Io(format!("{}: {e}", dir.display())))?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = entry.path();
        let file_type = entry
            .file_type()
            .map_err(|e| CoreError::Io(format!("{}: {e}", path.display())))?;
        if file_type.is_dir() {
            if SKIPPED_DIRS.contains(&name.as_str()) {
                continue;
            }
            collect_files(root, &path, out)?;
        } else if file_type.is_file() {
            let rel = path
                .strip_prefix(root)
                .map_err(|e| CoreError::Io(format!("{}: {e}", path.display())))?;
            let rel_slash = rel
                .components()
                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("/");
            out.push((rel_slash, path));
        }
    }
    Ok(())
}

/// Hash every regular file under `root` in sorted relative `/` path order, skipping `.git`,
/// `target`, and `node_modules`.
pub fn hash_worktree(root: &Path) -> Result<String, CoreError> {
    let mut files = Vec::new();
    collect_files(root, root, &mut files)?;
    files.sort_by(|a, b| a.0.cmp(&b.0));

    let mut digest = Digest128::new();
    for (rel, path) in files {
        let bytes =
            std::fs::read(&path).map_err(|e| CoreError::Io(format!("{}: {e}", path.display())))?;
        digest.add_file(&rel, &bytes);
    }
    Ok(digest.finish())
}

/// Persisted stall-guard state for one star.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct StallState {
    pub last_hash: Option<String>,
    pub unchanged_turns: u32,
}

/// Outcome of recording a worktree hash for a turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProgressVerdict {
    BaselineRecorded,
    Moved,
    Unchanged { streak: u32 },
    Stalled { streak: u32 },
}

/// Disk-backed stall guard for a single star.
pub struct StallGuard {
    path: PathBuf,
    max_unchanged: u32,
}

impl StallGuard {
    pub fn new(path: PathBuf, max_unchanged: u32) -> Self {
        Self {
            path,
            max_unchanged,
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn load(&self) -> Result<StallState, CoreError> {
        state_file::load(&self.path)
    }

    /// Compare `after_hash` against the previously persisted `last_hash`.
    /// First call records the baseline and returns `BaselineRecorded`.
    pub fn record_hash(&self, after_hash: &str) -> Result<ProgressVerdict, CoreError> {
        let mut state: StallState = state_file::load(&self.path)?;
        let verdict = match state.last_hash.as_deref() {
            None => {
                state.last_hash = Some(after_hash.to_string());
                state.unchanged_turns = 0;
                ProgressVerdict::BaselineRecorded
            }
            Some(prev) if prev == after_hash => {
                state.unchanged_turns = state.unchanged_turns.saturating_add(1);
                if state.unchanged_turns >= self.max_unchanged {
                    ProgressVerdict::Stalled {
                        streak: state.unchanged_turns,
                    }
                } else {
                    ProgressVerdict::Unchanged {
                        streak: state.unchanged_turns,
                    }
                }
            }
            Some(_) => {
                state.last_hash = Some(after_hash.to_string());
                state.unchanged_turns = 0;
                ProgressVerdict::Moved
            }
        };
        state_file::save(&self.path, &state)?;
        Ok(verdict)
    }

    /// Record a turn's `before_hash` and `after_hash`.
    /// When `before_hash == after_hash`, increments the unchanged streak immediately so two turns
    /// that each leave the worktree byte-identical trigger `ProgressVerdict::Stalled { streak: 2 }`.
    pub fn record_turn_pair(
        &self,
        before_hash: &str,
        after_hash: &str,
    ) -> Result<ProgressVerdict, CoreError> {
        let mut state: StallState = state_file::load(&self.path)?;
        state.last_hash = Some(after_hash.to_string());
        let verdict = if before_hash == after_hash {
            state.unchanged_turns = state.unchanged_turns.saturating_add(1);
            if state.unchanged_turns >= self.max_unchanged {
                ProgressVerdict::Stalled {
                    streak: state.unchanged_turns,
                }
            } else {
                ProgressVerdict::Unchanged {
                    streak: state.unchanged_turns,
                }
            }
        } else {
            state.unchanged_turns = 0;
            ProgressVerdict::Moved
        };
        state_file::save(&self.path, &state)?;
        Ok(verdict)
    }
}
