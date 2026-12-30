//! Line files: one record per line, each line ended with a newline. Three operations: `read`
//! gives every line with its number, `append` adds lines, `rewrite` writes the whole file.
//! None of them takes a lock: the store that calls them takes the file's lock
//! (`lock::FileLock`), so it can read and write under one hold. Each store keeps its own row
//! type and its own rule for a blank or bad line.
//!
//! The stores on this module are the chat thread store, the bug ledger, the pool edit ledger and
//! `frontdoor::label_costs` (the labelling costs with no chat thread). The fleet error record
//! (`fleet_errors.rs`) is not one of them: it keeps its own read
//! and write code, because it mends a line cut by a crash, syncs each append to disk, reads
//! bytes that are not UTF-8 and trims itself to a cap, none of which this module does (owner
//! ruling, 2026-12-25).

use crate::CoreError;
use std::io::Write;
use std::path::Path;

fn io_error(path: &Path, e: std::io::Error) -> CoreError {
    CoreError::Io(format!("{}: {e}", path.display()))
}

fn joined(lines: &[String]) -> String {
    let mut text = String::new();
    for line in lines {
        text.push_str(line);
        text.push('\n');
    }
    text
}

/// Every line of the file with its number, from 1, blank lines included. A missing file has no
/// lines.
pub fn read(path: &Path) -> Result<Vec<(usize, String)>, CoreError> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(io_error(path, e)),
    };
    Ok((1..).zip(text.lines().map(str::to_string)).collect())
}

/// Add `lines` at the end of the file (created when missing; its folder is not), each ended
/// with a newline, in one write.
pub fn append(path: &Path, lines: &[String]) -> Result<(), CoreError> {
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .and_then(|mut file| file.write_all(joined(lines).as_bytes()))
        .map_err(|e| io_error(path, e))
}

/// Write `lines`, each ended with a newline, as the whole file (`lock::write_whole`), so a
/// reader never sees half a file.
pub fn rewrite(path: &Path, lines: &[String]) -> Result<(), CoreError> {
    crate::lock::write_whole(path, joined(lines).as_bytes())
}
