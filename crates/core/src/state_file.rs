//! State files. A State file is a JSON file Switchboard owns and rewrites whole; a store that
//! two processes change takes a lock for the change. This module owns how one is read, written
//! and changed. Each store keeps its own type and says which lock wait and holder text it uses.
//!
//! The rules: a missing file gives the type's default; every write is whole (a temp file, then a
//! rename) and ends in one newline; `change` holds the file's lock from before the read until it
//! returns, and writes only when the closure says it changed something.
//!
//! Four stores take no lock of their own (owner ruling, 2026-12-25). Settings: only the window
//! writes it. The runner's `StateStore`: one runner per run folder, to be looked at again with
//! the runner's first face. `AutopilotState`: it is written inside the satellite lock or by the
//! one window. The backup manifest: it is written inside the backup's own swap.

use crate::lock::{self, FileLock};
use crate::CoreError;
use serde::{de::DeserializeOwned, Serialize};
use std::path::Path;
use std::time::Duration;

/// Read the State file at `path`.
/// - No file: `T::default()`. Nothing is created.
/// - A file that cannot be read: `CoreError::Io("<path>: <e>")`.
/// - A file that does not parse: `CoreError::Parse("<path>: <e>")`.
///
/// Takes no lock.
pub fn load<T: DeserializeOwned + Default>(path: &Path) -> Result<T, CoreError> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(T::default()),
        Err(e) => return Err(io_error(path, e)),
    };
    serde_json::from_str(&text).map_err(|e| parse_error(path, e))
}

/// Write `value` to `path` whole: make the parent folder, serialize as pretty JSON
/// (`serde_json::to_string_pretty`), add one trailing `\n`, write through
/// `lock::write_whole` (a temp file of this write's own, then a rename).
/// A folder that cannot be made is `CoreError::Io("<path>: <e>")`; a value that does
/// not serialize is `CoreError::Parse("<path>: <e>")`. `<path>` is always the State
/// file's path. Takes no lock.
pub fn save<T: Serialize + ?Sized>(path: &Path, value: &T) -> Result<(), CoreError> {
    make_parent(path)?;
    let mut text = serde_json::to_string_pretty(value).map_err(|e| parse_error(path, e))?;
    text.push('\n');
    lock::write_whole(path, text.as_bytes())
}

/// Change the State file at `path` under its lock, in this order:
/// 1. make the parent folder (a failure is `CoreError::Io("<path>: <e>")`);
/// 2. take the lock: `FileLock::take_for(path, wait, text)` when `holder` is
///    `Some(text)`, `FileLock::take(path, wait)` when it is `None`;
/// 3. `load` the value;
/// 4. run `change` on it; its `bool` says whether it changed anything;
/// 5. `save` only when that `bool` is true;
/// 6. return the closure's `R`. The lock is held from step 2 until return.
///
/// An `Err` from `change` writes nothing and is returned as it is.
pub fn change<T, R>(
    path: &Path,
    wait: Duration,
    holder: Option<&str>,
    change: impl FnOnce(&mut T) -> Result<(R, bool), CoreError>,
) -> Result<R, CoreError>
where
    T: DeserializeOwned + Default + Serialize,
{
    make_parent(path)?;
    let _held = match holder {
        Some(text) => FileLock::take_for(path, wait, text)?,
        None => FileLock::take(path, wait)?,
    };
    let mut value = load(path)?;
    let (out, changed) = change(&mut value)?;
    if changed {
        save(path, &value)?;
    }
    Ok(out)
}

fn make_parent(path: &Path) -> Result<(), CoreError> {
    match path.parent() {
        Some(dir) => std::fs::create_dir_all(dir).map_err(|e| io_error(path, e)),
        None => Ok(()),
    }
}

fn io_error(path: &Path, e: std::io::Error) -> CoreError {
    CoreError::Io(format!("{}: {e}", path.display()))
}

fn parse_error(path: &Path, e: serde_json::Error) -> CoreError {
    CoreError::Parse(format!("{}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    const SHORT: Duration = Duration::from_millis(50);

    /// A folder of this test's own, not made yet.
    fn scratch() -> PathBuf {
        std::env::temp_dir().join(format!("sb-537-{}", lock::run_tag()))
    }

    fn push(path: &Path, n: u32, changed: bool) -> Result<usize, CoreError> {
        change(path, SHORT, None, |items: &mut Vec<u32>| {
            items.push(n);
            Ok((items.len(), changed))
        })
    }

    #[test]
    fn load_of_a_missing_file_is_the_default_and_creates_nothing() {
        let dir = scratch();
        let items: Vec<u32> = load(&dir.join("state.json")).unwrap();
        assert!(items.is_empty());
        assert!(!dir.exists());
    }

    #[test]
    fn load_names_the_path_of_a_file_it_cannot_parse_or_read() {
        let dir = scratch();
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("state.json");
        std::fs::write(&path, "null").unwrap();
        let name = path.display().to_string();
        match load::<Vec<u32>>(&path) {
            Err(CoreError::Parse(message)) => assert!(message.starts_with(&name), "{message}"),
            other => panic!("not a parse error: {other:?}"),
        }
        let name = dir.display().to_string();
        match load::<Vec<u32>>(&dir) {
            Err(CoreError::Io(message)) => assert!(message.starts_with(&name), "{message}"),
            other => panic!("not an io error: {other:?}"),
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn save_makes_the_folder_and_writes_the_whole_file() {
        let dir = scratch();
        let path = dir.join("state.json");
        save(&path, [1u32, 2].as_slice()).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "[\n  1,\n  2\n]\n");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        assert_eq!(load::<Vec<u32>>(&path).unwrap(), [1, 2]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_change_that_changed_nothing_writes_nothing() {
        let dir = scratch();
        let path = dir.join("state.json");
        push(&path, 1, false).unwrap();
        assert!(!path.exists());
        std::fs::write(&path, "[7]").unwrap();
        push(&path, 1, false).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "[7]");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_change_writes_and_returns_what_the_closure_gave() {
        let dir = scratch();
        let path = dir.join("state.json");
        assert_eq!(push(&path, 1, true).unwrap(), 1);
        assert_eq!(push(&path, 2, true).unwrap(), 2);
        assert_eq!(load::<Vec<u32>>(&path).unwrap(), [1, 2]);
        assert!(!lock::held(&path));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_closure_error_writes_nothing_and_comes_back() {
        let dir = scratch();
        let path = dir.join("state.json");
        let result: Result<(), CoreError> =
            change(&path, SHORT, Some("a test"), |items: &mut Vec<u32>| {
                items.push(1);
                Err(CoreError::Parse("no".to_string()))
            });
        assert!(matches!(result, Err(CoreError::Parse(message)) if message == "no"));
        assert!(!path.exists());
        assert!(!lock::held(&path));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_change_does_not_pass_another_holders_lock() {
        let dir = scratch();
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("state.json");
        let other = FileLock::take(&path, SHORT).unwrap();
        assert!(matches!(push(&path, 1, true), Err(CoreError::Io(_))));
        assert!(!path.exists());
        drop(other);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
