//! The Constellation read model (`read::constellation`): one repo's constellation, the
//! no-snapshot and unknown-repo answers, and the warnings a corrupt snapshot leaves.

use std::path::{Path, PathBuf};

use switchboard_core::github::snapshot::SnapshotStore;
use switchboard_core::github::{Issue, RepoSnapshot};
use switchboard_core::read::constellation::load;

/// 2026-11-08T07:00:00Z
const NOW: i64 = 1_794_121_200;

fn data_dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sb-constellation-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// `owner/good` with #1 and #2 open and #3 closed, all on one feature.
fn save_good(data: &Path) {
    let issue = |number: u64, state: &str| Issue {
        number,
        title: format!("Issue {number}"),
        state: state.to_string(),
        labels: vec!["feature:core".to_string()],
        ..Issue::default()
    };
    let snap = RepoSnapshot {
        repo: "owner/good".to_string(),
        read_at: NOW - 60,
        issues: vec![issue(1, "open"), issue(2, "open"), issue(3, "closed")],
        roadmap_md: Some("features:\n- core: The core (release: 1.0)\n".to_string()),
        ..RepoSnapshot::default()
    };
    SnapshotStore::new(data).save(&snap).unwrap();
}

#[test]
fn a_bare_name_and_owner_name_both_find_the_constellation() {
    let dir = data_dir("names");
    save_good(&dir);

    let bare = load(&dir, None, NOW, "good").unwrap();
    let full = load(&dir, None, NOW, "owner/good").unwrap();

    for answer in [&bare, &full] {
        let c = answer.constellation.as_ref().expect("the constellation");
        assert_eq!(c.repo, "owner/good");
        assert!(!answer.no_snapshot);
        assert!(answer.warnings.is_empty());
    }
}

#[test]
fn an_unknown_repo_is_none_and_not_no_snapshot() {
    let dir = data_dir("unknown");
    save_good(&dir);

    let answer = load(&dir, None, NOW, "owner/nope").unwrap();

    assert!(answer.constellation.is_none());
    assert!(!answer.no_snapshot);
}

#[test]
fn no_snapshot_is_no_snapshot() {
    let dir = data_dir("none");

    let answer = load(&dir, None, NOW, "owner/good").unwrap();

    assert!(answer.constellation.is_none());
    assert!(answer.no_snapshot);
}

#[test]
fn a_corrupt_snapshot_of_another_repo_is_a_warning_beside_the_constellation() {
    let dir = data_dir("corrupt");
    save_good(&dir);
    let bad = SnapshotStore::new(&dir).path_for("owner/bad");
    std::fs::write(&bad, "[1, 2").unwrap();

    let answer = load(&dir, None, NOW, "owner/good").unwrap();

    let c = answer.constellation.expect("the constellation");
    assert_eq!(c.repo, "owner/good");
    assert!(!answer.no_snapshot);
    assert_eq!(answer.warnings.len(), 1);
    assert_eq!(answer.warnings[0].file, bad.display().to_string());
}
