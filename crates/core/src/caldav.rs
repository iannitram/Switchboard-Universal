//! Pure-Rust RFC 5545 `VTODO` directory reader and completion writer (`WAIT-1`, `WAIT-2`, `U7`).

use crate::lock::{write_whole, FileLock};
use crate::waiting::CalDav;
use crate::CoreError;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

const LOCK_WAIT: Duration = Duration::from_secs(10);
const DEFAULT_COMPLETED_UTC: &str = "20261230T000000Z";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VtodoEntry {
    pub uid: String,
    pub summary: String,
    pub status: Option<String>,
    pub completed: bool,
}

fn unfold_ics_lines(ics_text: &str) -> Result<Vec<String>, CoreError> {
    // Unfold on raw bytes first so RFC 5545 byte-level folding that splits a multi-byte UTF-8
    // codepoint across CRLF + SPACE/TAB reassembles into valid UTF-8!
    let bytes = ics_text.as_bytes();
    let mut raw_lines: Vec<Vec<u8>> = Vec::new();
    let mut start = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'\n' {
            let end = if i > start && bytes[i - 1] == b'\r' {
                i - 1
            } else {
                i
            };
            let slice = &bytes[start..end];
            if let Some((&first, rest)) = slice.split_first() {
                if (first == b' ' || first == b'\t') && !raw_lines.is_empty() {
                    if let Some(prev) = raw_lines.last_mut() {
                        prev.extend_from_slice(rest);
                    }
                } else {
                    raw_lines.push(slice.to_vec());
                }
            } else {
                raw_lines.push(Vec::new());
            }
            start = i + 1;
        }
        i += 1;
    }
    if start < bytes.len() {
        let end = if bytes.last() == Some(&b'\r') {
            bytes.len() - 1
        } else {
            bytes.len()
        };
        let slice = &bytes[start..end];
        if let Some((&first, rest)) = slice.split_first() {
            if (first == b' ' || first == b'\t') && !raw_lines.is_empty() {
                if let Some(prev) = raw_lines.last_mut() {
                    prev.extend_from_slice(rest);
                }
            } else {
                raw_lines.push(slice.to_vec());
            }
        } else {
            raw_lines.push(Vec::new());
        }
    }

    raw_lines
        .into_iter()
        .map(|b| {
            String::from_utf8(b)
                .map_err(|e| CoreError::Parse(format!("invalid UTF-8 in unfolded ICS line: {e}")))
        })
        .collect()
}

fn split_property(line: &str) -> Option<(String, &str)> {
    let mut in_quotes = false;
    let mut colon = None;
    for (i, ch) in line.char_indices() {
        match ch {
            '"' => in_quotes = !in_quotes,
            ':' if !in_quotes => {
                colon = Some(i);
                break;
            }
            _ => {}
        }
    }
    let idx = colon?;
    let name = line[..idx]
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_uppercase();
    if name.is_empty() {
        return None;
    }
    Some((name, &line[idx + 1..]))
}

fn unescape_ics_text(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some('n' | 'N') => out.push('\n'),
                Some(',') => out.push(','),
                Some(';') => out.push(';'),
                Some('\\') => out.push('\\'),
                Some(o) => {
                    out.push('\\');
                    out.push(o);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(ch);
        }
    }
    out
}

pub fn parse_ics_vtodos(ics_text: &str) -> Result<Vec<VtodoEntry>, CoreError> {
    let mut entries = Vec::new();
    let mut seen_uids = std::collections::BTreeSet::new();
    let mut in_vtodo = false;
    let mut sub_depth = 0usize;
    let mut uid: Option<String> = None;
    let mut summary = String::new();
    let mut status: Option<String> = None;
    let mut has_completed = false;

    for line in unfold_ics_lines(ics_text)? {
        let Some((name, value)) = split_property(&line) else {
            continue;
        };
        let val_upper = value.trim().to_ascii_uppercase();
        if name == "BEGIN" && val_upper == "VTODO" {
            if in_vtodo {
                return Err(CoreError::Parse("nested BEGIN:VTODO".into()));
            }
            in_vtodo = true;
            sub_depth = 0;
            uid = None;
            summary.clear();
            status = None;
            has_completed = false;
            continue;
        }
        if name == "END" && val_upper == "VTODO" {
            if !in_vtodo {
                return Err(CoreError::Parse("END:VTODO without BEGIN:VTODO".into()));
            }
            if sub_depth != 0 {
                return Err(CoreError::Parse(
                    "unclosed subcomponent inside VTODO".into(),
                ));
            }
            let uid_val = uid
                .take()
                .map(|u| u.trim().to_string())
                .filter(|u| !u.is_empty())
                .ok_or_else(|| CoreError::Parse("VTODO missing UID".into()))?;
            if !seen_uids.insert(uid_val.clone()) {
                return Err(CoreError::Parse(format!("duplicate VTODO UID `{uid_val}`")));
            }
            let completed = has_completed
                || matches!(
                    status.as_deref().map(str::to_ascii_uppercase).as_deref(),
                    Some("COMPLETED" | "CANCELLED")
                );
            entries.push(VtodoEntry {
                uid: uid_val,
                summary: std::mem::take(&mut summary),
                status: status.take(),
                completed,
            });
            in_vtodo = false;
            continue;
        }
        if !in_vtodo {
            continue;
        }
        if name == "BEGIN" {
            sub_depth += 1;
            continue;
        }
        if name == "END" {
            if sub_depth == 0 {
                return Err(CoreError::Parse(format!(
                    "unexpected END:{val_upper} inside VTODO"
                )));
            }
            sub_depth -= 1;
            continue;
        }
        if sub_depth > 0 {
            continue;
        }
        match name.as_str() {
            "UID" => uid = Some(unescape_ics_text(value)),
            "SUMMARY" => summary = unescape_ics_text(value),
            "STATUS" => status = Some(unescape_ics_text(value).trim().to_string()),
            "COMPLETED" if !value.trim().is_empty() => has_completed = true,
            _ => {}
        }
    }
    if in_vtodo {
        return Err(CoreError::Parse("unclosed BEGIN:VTODO".into()));
    }
    Ok(entries)
}

fn validate_completed_utc(ts: &str) -> Result<(), CoreError> {
    let b = ts.as_bytes();
    let ok = b.len() == 16
        && b[8] == b'T'
        && b[15] == b'Z'
        && b.iter()
            .enumerate()
            .all(|(i, c)| i == 8 || i == 15 || c.is_ascii_digit());
    if !ok {
        return Err(CoreError::Refused(format!("invalid completed_utc `{ts}`")));
    }
    Ok(())
}

pub fn mark_ics_vtodo_completed(
    ics_text: &str,
    target_uid: &str,
    completed_utc: &str,
) -> Result<Option<String>, CoreError> {
    let trimmed_target = target_uid.trim();
    if trimmed_target.is_empty() || target_uid.chars().any(char::is_control) {
        return Err(CoreError::Refused("invalid target_uid".into()));
    }
    validate_completed_utc(completed_utc)?;

    let mut output = Vec::new();
    let mut block: Vec<(usize, String)> = Vec::new();
    let mut in_vtodo = false;
    let mut sub_depth = 0usize;
    let mut found = false;

    for line in unfold_ics_lines(ics_text)? {
        if let Some((name, value)) = split_property(&line) {
            let val_upper = value.trim().to_ascii_uppercase();
            if name == "BEGIN" && val_upper == "VTODO" {
                if in_vtodo {
                    return Err(CoreError::Parse("nested BEGIN:VTODO".into()));
                }
                in_vtodo = true;
                sub_depth = 0;
                block.clear();
                block.push((0, line));
                continue;
            }
            if name == "END" && val_upper == "VTODO" && in_vtodo {
                if sub_depth != 0 {
                    return Err(CoreError::Parse(
                        "unclosed subcomponent inside VTODO".into(),
                    ));
                }
                let is_target = block.iter().any(|(d, bl)| {
                    *d == 0
                        && split_property(bl).is_some_and(|(n, v)| {
                            n == "UID" && unescape_ics_text(v).trim() == trimmed_target
                        })
                });
                if is_target {
                    if found {
                        return Err(CoreError::Parse(format!(
                            "duplicate VTODO UID `{trimmed_target}`"
                        )));
                    }
                    found = true;
                    let (mut saw_status, mut saw_completed) = (false, false);
                    for (d, bl) in block.drain(..) {
                        if d == 0 {
                            match split_property(&bl).map(|(n, _)| n).as_deref() {
                                Some("STATUS") => {
                                    if !saw_status {
                                        output.push("STATUS:COMPLETED".into());
                                        saw_status = true;
                                    }
                                    continue;
                                }
                                Some("COMPLETED") => {
                                    if !saw_completed {
                                        output.push(format!("COMPLETED:{completed_utc}"));
                                        saw_completed = true;
                                    }
                                    continue;
                                }
                                _ => {}
                            }
                        }
                        output.push(bl);
                    }
                    if !saw_status {
                        output.push("STATUS:COMPLETED".into());
                    }
                    if !saw_completed {
                        output.push(format!("COMPLETED:{completed_utc}"));
                    }
                } else {
                    for (_, bl) in block.drain(..) {
                        output.push(bl);
                    }
                }
                output.push(line);
                in_vtodo = false;
                continue;
            }
            if in_vtodo && name == "BEGIN" {
                sub_depth += 1;
                block.push((sub_depth, line));
                continue;
            }
            if in_vtodo && name == "END" {
                if sub_depth == 0 {
                    return Err(CoreError::Parse(format!(
                        "unexpected END:{val_upper} inside VTODO"
                    )));
                }
                block.push((sub_depth, line));
                sub_depth -= 1;
                continue;
            }
        }
        if in_vtodo {
            block.push((sub_depth, line));
        } else {
            output.push(line);
        }
    }
    if in_vtodo {
        return Err(CoreError::Parse("unclosed BEGIN:VTODO".into()));
    }
    if !found {
        return Ok(None);
    }
    let sep = if ics_text.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let mut rendered = output.join(sep);
    rendered.push_str(sep);
    Ok(Some(rendered))
}

pub struct DirectoryCalDav {
    dir: PathBuf,
    completed_utc: String,
}

impl DirectoryCalDav {
    #[must_use]
    pub fn new(dir: &Path) -> Self {
        Self {
            dir: dir.to_path_buf(),
            completed_utc: DEFAULT_COMPLETED_UTC.to_string(),
        }
    }

    #[must_use]
    pub fn with_completed_utc(mut self, completed_utc: &str) -> Self {
        self.completed_utc = completed_utc.to_string();
        self
    }

    pub fn store_credential(&self, _token: &str, owner_approved: bool) -> Result<(), CoreError> {
        if !owner_approved {
            return Err(CoreError::Refused(
                "storing a credential requires explicit owner approval (R34)".into(),
            ));
        }
        Err(CoreError::Refused(
            "DirectoryCalDav stores zero credentials on disk (U7/R34)".into(),
        ))
    }

    fn sorted_ics_files(&self) -> Result<Vec<PathBuf>, CoreError> {
        if !self.dir.exists() {
            return Ok(Vec::new());
        }
        let mut files = Vec::new();
        for entry in std::fs::read_dir(&self.dir).map_err(|e| CoreError::Io(e.to_string()))? {
            let entry = entry.map_err(|e| CoreError::Io(e.to_string()))?;
            let ft = entry
                .file_type()
                .map_err(|e| CoreError::Io(e.to_string()))?;
            let path = entry.path();
            if ft.is_file() && path.extension().and_then(|s| s.to_str()) == Some("ics") {
                files.push(path);
            }
        }
        files.sort();
        Ok(files)
    }
}

impl CalDav for DirectoryCalDav {
    fn open_tasks(&self) -> Result<Vec<(String, String)>, CoreError> {
        let mut open = BTreeMap::new();
        for path in self.sorted_ics_files()? {
            let text = std::fs::read_to_string(&path).map_err(|e| CoreError::Io(e.to_string()))?;
            for entry in parse_ics_vtodos(&text)? {
                if !entry.completed {
                    open.entry(entry.uid).or_insert(entry.summary);
                }
            }
        }
        Ok(open.into_iter().collect())
    }

    fn mark_done(&self, uid: &str) -> Result<(), CoreError> {
        if uid.trim().is_empty() || uid.chars().any(char::is_control) {
            return Err(CoreError::Refused(
                "CalDAV task uid must be non-empty without control characters".into(),
            ));
        }
        validate_completed_utc(&self.completed_utc)?;
        if !self.dir.exists() {
            return Err(CoreError::Refused(format!("CalDAV task `{uid}` not found")));
        }
        let lock_target = self.dir.join(".caldav.target");
        let _lock = FileLock::take(&lock_target, LOCK_WAIT)?;
        let mut matched = false;
        for path in self.sorted_ics_files()? {
            let text = std::fs::read_to_string(&path).map_err(|e| CoreError::Io(e.to_string()))?;
            if let Some(updated) = mark_ics_vtodo_completed(&text, uid, &self.completed_utc)? {
                write_whole(&path, updated.as_bytes())?;
                matched = true;
            }
        }
        if !matched {
            return Err(CoreError::Refused(format!("CalDAV task `{uid}` not found")));
        }
        Ok(())
    }
}
