//! GH-1 (#580): a view names what a read left out. A snapshot whose `partial` list is not empty
//! gives one warning for each cut-short list, through `read::snapshots`, and the views carry it.

use std::path::{Path, PathBuf};

use switchboard_core::github::snapshot::SnapshotStore;
use switchboard_core::github::{Issue, RepoSnapshot};
use switchboard_core::read::{is_cap_warning, sky, snapshots, waiting, Warning};

/// 2026-11-08T07:00:00Z
const NOW: i64 = 1_794_121_200;

fn data_dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sb-partial-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// `o/a`, one open issue, cut short at the issues cap and the pull request cap.
fn save_partial(data: &Path) {
    let snap = RepoSnapshot {
        repo: "o/a".to_string(),
        read_at: NOW - 60,
        issues: vec![Issue {
            number: 1,
            title: "Cut short".to_string(),
            state: "open".to_string(),
            labels: vec!["feature:core".to_string()],
            ..Issue::default()
        }],
        partial: vec!["issues".to_string(), "pulls".to_string()],
        ..RepoSnapshot::default()
    };
    SnapshotStore::new(data).save(&snap).unwrap();
}

fn reasons(warnings: &[switchboard_core::read::Warning]) -> Vec<(String, String)> {
    warnings
        .iter()
        .map(|w| (w.file.clone(), w.reason.clone()))
        .collect()
}

#[test]
fn a_partial_snapshot_gives_one_warning_for_each_cut_short_list() {
    let dir = data_dir("two");
    save_partial(&dir);

    let (_, warnings) = snapshots(&dir).unwrap();

    assert_eq!(
        reasons(&warnings),
        vec![
            (
                "o/a".to_string(),
                "o/a: the read stopped at 1000 issues; the rest is not shown".to_string()
            ),
            (
                "o/a".to_string(),
                "o/a: the read stopped at 50 pull requests; the rest is not shown".to_string()
            ),
        ]
    );
}

#[test]
fn a_snapshot_file_that_does_not_read_is_warned_before_the_cap_warnings() {
    let dir = data_dir("order");
    save_partial(&dir);
    let bad = SnapshotStore::new(&dir).path_for("o/bad");
    std::fs::write(&bad, "[1, 2").unwrap();

    let (_, warnings) = snapshots(&dir).unwrap();

    assert_eq!(warnings.len(), 3);
    assert_eq!(warnings[0].file, bad.display().to_string());
    assert_eq!(warnings[1].file, "o/a");
    assert_eq!(warnings[2].file, "o/a");
}

#[test]
fn a_snapshot_with_no_partial_list_gives_no_cap_warning() {
    let dir = data_dir("whole");
    let snap = RepoSnapshot {
        repo: "o/whole".to_string(),
        read_at: NOW - 60,
        ..RepoSnapshot::default()
    };
    SnapshotStore::new(&dir).save(&snap).unwrap();

    let (snaps, warnings) = snapshots(&dir).unwrap();

    assert_eq!(snaps.len(), 1);
    assert!(warnings.is_empty());
}

#[test]
fn the_waiting_and_sky_views_carry_the_cap_warnings() {
    let dir = data_dir("views");
    save_partial(&dir);
    let expected = vec![
        (
            "o/a".to_string(),
            "o/a: the read stopped at 1000 issues; the rest is not shown".to_string(),
        ),
        (
            "o/a".to_string(),
            "o/a: the read stopped at 50 pull requests; the rest is not shown".to_string(),
        ),
    ];

    let waiting_answer = waiting::load(&dir, NOW).unwrap();
    assert_eq!(reasons(&waiting_answer.warnings), expected);

    let sky_answer = sky::load(&dir, None, NOW).unwrap();
    assert_eq!(reasons(&sky_answer.warnings), expected);
}

#[test]
fn only_a_warning_built_for_a_cap_is_a_cap_warning() {
    let dir = data_dir("told-apart");
    save_partial(&dir);
    let bad = SnapshotStore::new(&dir).path_for("o/bad");
    std::fs::write(&bad, "[1, 2").unwrap();

    let (_, warnings) = snapshots(&dir).unwrap();

    let told: Vec<bool> = warnings.iter().map(is_cap_warning).collect();
    assert_eq!(told, [false, true, true]);
    // A file's error text that happens to end as a cap warning does is still a file's warning.
    let file = Warning {
        file: "/d/snapshot/o__a.json".to_string(),
        reason: "parse: /d/snapshot/o__a.json: the rest is not shown".to_string(),
    };
    assert!(!is_cap_warning(&file));
    // So is one that names its file first but says something else.
    let other = Warning {
        file: "o/a".to_string(),
        reason: "o/a: denied; the rest is not shown".to_string(),
    };
    assert!(!is_cap_warning(&other));
}

#[test]
fn every_capped_list_is_named_with_its_cap_and_any_other_word_is_skipped() {
    let dir = data_dir("words");
    let snap = RepoSnapshot {
        repo: "o/a".to_string(),
        read_at: NOW - 60,
        partial: ["labels", "stars", "milestones"]
            .map(str::to_string)
            .to_vec(),
        ..RepoSnapshot::default()
    };
    SnapshotStore::new(&dir).save(&snap).unwrap();

    let (_, warnings) = snapshots(&dir).unwrap();

    let reasons: Vec<&str> = warnings.iter().map(|w| w.reason.as_str()).collect();
    assert_eq!(
        reasons,
        [
            "o/a: the read stopped at 100 labels; the rest is not shown",
            "o/a: the read stopped at 50 milestones; the rest is not shown",
        ]
    );
}
