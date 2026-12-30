//! GH-1, GH-3: the app's poll. With a list I picked, the repos to read are that list and nothing
//! else; with a copy made elsewhere or none, the copy's order and then every stored repo.
//! The poll thread is in app/src-tauri/src/main.rs: it calls `tick` every `TICK_EVERY_SECS` and
//! sends `SNAPSHOT_EVENT`. The Sky's Refresh button calls the Tauri command `refresh_all`.

use super::poll::Poller;
use super::snapshot::SnapshotStore;
use super::transport::GitHubTransport;
use crate::clock::{Clock, UnixSeconds};
use crate::sky::model::PRIORITY_FILE;
use crate::sky::priority;
use crate::waiting;
use crate::CoreError;
use std::path::Path;

/// GH-1: the Tauri event the poll thread sends after each tick, with the repos it read.
pub const SNAPSHOT_EVENT: &str = "snapshot";

/// GH-1: the poll thread wakes this often; a tick reads only the repos whose snapshot is due.
pub const TICK_EVERY_SECS: u64 = 60;

/// GH-1: the repos to read. With a list I picked, that list and nothing else; with a copy made
/// elsewhere or none, the copy's order (each once) and then every other repo in the snapshot
/// store, by name, a snapshot file that does not read included. No copy and no snapshot is no
/// repos.
pub fn repos(data_dir: &Path) -> Result<Vec<String>, CoreError> {
    let mut out: Vec<String> = Vec::new();
    let path = data_dir.join(PRIORITY_FILE);
    match std::fs::read_to_string(&path) {
        Ok(text) => {
            for repo in priority::parse(&text)?.order {
                if !out.contains(&repo) {
                    out.push(repo);
                }
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(CoreError::Io(format!("{}: {e}", path.display()))),
    }
    // A snapshot file that does not read is still a repo to read, so the next read replaces it
    // (#350).
    let (snaps, unreadable) = SnapshotStore::new(data_dir).load_each()?;
    let mut stored: Vec<String> = snaps.into_iter().map(|snap| snap.repo).collect();
    stored.extend(unreadable.into_iter().map(|bad| bad.repo));
    stored.sort();
    for repo in stored {
        if !out.contains(&repo) {
            out.push(repo);
        }
    }
    Ok(out)
}

/// Save the repos I picked and answer the ones this save took off the list, in their previous
/// order (including a repo that was read only because its snapshot was stored).
pub fn pick(data_dir: &Path, order: &[String], now: UnixSeconds) -> Result<Vec<String>, CoreError> {
    let before = repos(data_dir).unwrap_or_default();
    priority::write(data_dir, order, now)?;
    Ok(before.into_iter().filter(|r| !order.contains(r)).collect())
}

/// The plain line both faces show when a save takes repos off the list (`None` when none were).
pub fn taken_off_line(removed: &[String]) -> Option<String> {
    if removed.is_empty() {
        return None;
    }
    Some(format!(
        "Taken off the list: {}. A repo off the list is no longer read, shown or backed up weekly; its stored data and its backups stay on disk.",
        removed.join(", ")
    ))
}

/// GH-1: one tick of the poll: read the repos whose snapshot is 10 minutes old or missing.
/// Answers the repos read.
pub fn tick(
    transport: &dyn GitHubTransport,
    data_dir: &Path,
    clock: &dyn Clock,
) -> Result<Vec<String>, CoreError> {
    let store = SnapshotStore::new(data_dir);
    let read = repos(data_dir).and_then(|repos| {
        Poller {
            transport,
            store: &store,
            clock,
            repos,
        }
        .tick()
    });
    record_seen_after_read(data_dir);
    read
}

/// WAIT-3: the times items first showed, recorded after each read. A failure here is ignored:
/// the read it follows still succeeds, and the next read records again.
fn record_seen_after_read(data_dir: &Path) {
    let _ = waiting::record_seen(data_dir);
}

/// GH-1: the Refresh button: read every repo now, whatever its age. Answers the repos read.
pub fn refresh_all(
    transport: &dyn GitHubTransport,
    data_dir: &Path,
    clock: &dyn Clock,
) -> Result<Vec<String>, CoreError> {
    let store = SnapshotStore::new(data_dir);
    let read = repos(data_dir).and_then(|repos| {
        Poller {
            transport,
            store: &store,
            clock,
            repos,
        }
        .refresh_all()
    });
    record_seen_after_read(data_dir);
    read
}

/// GH-3: refresh-on-action: a write to `repo` reads that repo once, listed or not.
pub fn after_write(
    transport: &dyn GitHubTransport,
    data_dir: &Path,
    clock: &dyn Clock,
    repo: &str,
) -> Result<(), CoreError> {
    let store = SnapshotStore::new(data_dir);
    let read = Poller {
        transport,
        store: &store,
        clock,
        repos: vec![repo.to_string()],
    }
    .after_write(repo);
    record_seen_after_read(data_dir);
    read
}
