//! The Sky read model (`read::sky`): the model, the rows and the warnings.

use std::path::{Path, PathBuf};

use switchboard_core::github::snapshot::SnapshotStore;
use switchboard_core::github::{Issue, RepoSnapshot};
use switchboard_core::joblog;
use switchboard_core::read::sky::load;

/// 2026-11-08T07:00:00Z
const NOW: i64 = 1_794_121_200;

fn data_dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sb-reads-{tag}-{}", std::process::id()));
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
fn a_corrupt_snapshot_is_a_warning_and_the_good_repo_keeps_its_constellation() {
    let dir = data_dir("corrupt");
    save_good(&dir);
    let bad = SnapshotStore::new(&dir).path_for("owner/bad");
    std::fs::write(&bad, "[1, 2").unwrap();

    let answer = load(&dir, None, NOW).unwrap();

    let model = answer.model.unwrap();
    let repos: Vec<&str> = model
        .constellations
        .iter()
        .map(|c| c.repo.as_str())
        .collect();
    assert_eq!(repos, vec!["owner/good"]);
    assert_eq!(answer.warnings.len(), 1);
    assert_eq!(answer.warnings[0].file, bad.display().to_string());
}

#[test]
fn no_snapshot_gives_no_model_and_keeps_the_warnings() {
    let dir = data_dir("none");
    let bad = SnapshotStore::new(&dir).path_for("owner/bad");
    std::fs::create_dir_all(bad.parent().unwrap()).unwrap();
    std::fs::write(&bad, "[1, 2").unwrap();
    // Not read either: with no snapshot there is nothing to order.
    std::fs::write(dir.join("priority.json"), "{trunc").unwrap();

    let answer = load(&dir, None, NOW).unwrap();

    assert!(answer.model.is_none());
    assert!(answer.rows.is_empty());
    assert_eq!(answer.warnings.len(), 1);
    assert_eq!(answer.warnings[0].file, bad.display().to_string());
}

#[test]
fn a_ledger_that_does_not_read_is_one_warning_and_no_job() {
    let dir = data_dir("badledger");
    save_good(&dir);
    let good = dir.join("m1.jsonl");
    std::fs::write(&good, "{\"event\":\"start\",\"id\":\"owner/good#1\"}\n").unwrap();
    // A folder is a read error that is not "not found".
    let folder = dir.join("m2.jsonl");
    std::fs::create_dir_all(&folder).unwrap();
    let files = [good, folder.clone()];
    let why = joblog::read_ledger(&files).unwrap_err().to_string();

    let answer = load(&dir, Some(&files), NOW).unwrap();

    let model = answer.model.unwrap();
    let stars = &model.constellations[0].features[0].stars;
    assert!(stars.iter().all(|s| !s.in_flight && s.job.is_none()));
    assert_eq!(answer.warnings.len(), 1);
    assert_eq!(answer.warnings[0].file, folder.display().to_string());
    assert_eq!(answer.warnings[0].reason, why);
}

#[test]
fn a_job_in_flight_marks_its_star() {
    let dir = data_dir("job");
    save_good(&dir);
    let file = dir.join("m1.jsonl");
    std::fs::write(
        &file,
        "{\"event\":\"start\",\"id\":\"owner/good#2\",\"lane\":\"qwen\"}\n",
    )
    .unwrap();

    let answer = load(&dir, Some(&[file]), NOW).unwrap();

    let model = answer.model.unwrap();
    let flying: Vec<u64> = model.constellations[0].features[0]
        .stars
        .iter()
        .filter(|s| s.in_flight)
        .map(|s| s.number)
        .collect();
    assert_eq!(flying, vec![2]);
    assert!(answer.warnings.is_empty());
}

#[test]
fn each_row_counts_the_snapshots_open_issues() {
    let dir = data_dir("rows");
    save_good(&dir);
    let other = RepoSnapshot {
        repo: "owner/other".to_string(),
        ..RepoSnapshot::default()
    };
    SnapshotStore::new(&dir).save(&other).unwrap();

    let answer = load(&dir, None, NOW).unwrap();

    let mut open: Vec<(&str, usize)> = answer
        .rows
        .iter()
        .map(|r| (r.repo.as_str(), r.open))
        .collect();
    open.sort();
    assert_eq!(open, vec![("owner/good", 2), ("owner/other", 0)]);
}
