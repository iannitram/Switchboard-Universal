//! `refresh`'s unchanged answer sets `read_at` and the ETag on the snapshot that is in the file
//! at that moment (`SnapshotStore::change`), so a snapshot another process saved while the check
//! ran is kept. `refresh_with` runs in-process; the other process is a save made inside the
//! fake transport's check, so nothing here depends on timing.

// The binary crate has no library target, so the sources are compiled in directly.
#[path = "../src/main.rs"]
mod app;
// `cli.rs` reads `super::parse_args`, so it sits at this root beside the parser's import.
#[path = "../src/cli.rs"]
#[allow(dead_code, clippy::duplicate_mod)]
mod cli;

#[allow(unused_imports)]
use app::{parse_args, Args};

use std::path::PathBuf;
use std::process::ExitCode;

use cli::refresh_with;
use serde_json::Value;
use switchboard_core::clock::FixedClock;
use switchboard_core::github::snapshot::SnapshotStore;
use switchboard_core::github::transport::{GitHubTransport, RestAnswer};
use switchboard_core::github::RepoSnapshot;
use switchboard_core::CoreError;

const T0: i64 = 1_800_000_000;

/// The check answers 304 after `meanwhile` was saved through a store of its own.
struct SavedMeanwhile {
    data: PathBuf,
    meanwhile: RepoSnapshot,
}

impl GitHubTransport for SavedMeanwhile {
    fn graphql(&self, _query: &str, _variables: &Value) -> Result<Value, CoreError> {
        panic!("an unchanged repo is not read again")
    }

    fn rest_get(&self, _path: &str, _etag: Option<&str>) -> Result<RestAnswer, CoreError> {
        SnapshotStore::new(&self.data).save(&self.meanwhile)?;
        Ok(RestAnswer {
            status: 304,
            etag: Some("\"e2\"".to_string()),
            body: Value::Null,
        })
    }
}

fn snapshot(label: &str) -> RepoSnapshot {
    RepoSnapshot {
        repo: "o/a".to_string(),
        read_at: T0,
        etag: Some("\"e1\"".to_string()),
        labels: vec![label.to_string()],
        ..Default::default()
    }
}

#[test]
fn a_snapshot_saved_during_the_unchanged_check_is_kept() {
    let data = std::env::temp_dir().join(format!("sb-refresh-change-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    let store = SnapshotStore::new(&data);
    store.save(&snapshot("old")).unwrap();
    let transport = SavedMeanwhile {
        data: data.clone(),
        meanwhile: snapshot("new"),
    };
    let clock = FixedClock::at(T0 + 60);
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = refresh_with(&transport, &data, &clock, false, &mut out, &mut err);
    assert_eq!(code, ExitCode::SUCCESS, "{}", String::from_utf8_lossy(&err));
    assert_eq!(String::from_utf8(out).unwrap(), "o/a: unchanged\n");
    let mut want = snapshot("new");
    want.read_at = T0 + 60;
    want.etag = Some("\"e2\"".to_string());
    assert_eq!(store.load("o/a").unwrap().unwrap(), want);
}
