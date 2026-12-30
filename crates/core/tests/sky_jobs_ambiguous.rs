//! SKY-4: a bare ledger id matching two owners' repos marks neither and warns in Sky and Star.

use serde_json::json;
use std::path::{Path, PathBuf};
use switchboard_core::github::snapshot::SnapshotStore;
use switchboard_core::github::{Issue, RepoSnapshot};
use switchboard_core::sky::jobs::{ambiguous_ids, in_flight};

const NOW: i64 = 1_794_121_200;

fn data_dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sb-ambig-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn save_two_owners(data: &Path) {
    for repo in ["a/good", "b/good"] {
        SnapshotStore::new(data)
            .save(&RepoSnapshot {
                repo: repo.to_string(),
                read_at: NOW - 60,
                issues: [2, 3]
                    .into_iter()
                    .map(|n| Issue {
                        number: n,
                        title: format!("Issue {n}"),
                        state: "open".to_string(),
                        labels: vec!["feature:core".to_string()],
                        ..Issue::default()
                    })
                    .collect(),
                roadmap_md: Some("features:\n- core: The core (release: 1.0)\n".to_string()),
                ..RepoSnapshot::default()
            })
            .unwrap();
    }
}

#[test]
fn bare_id_matching_two_repos_gives_no_job_and_is_ambiguous() {
    let two = vec!["a/good".to_string(), "b/good".to_string()];
    let one = vec!["a/good".to_string()];
    let start = vec![json!({"event":"start","id":"good#2","lane":"qwen","machine":"m1"})];
    assert!(in_flight(&start, &two).is_empty());
    assert_eq!(in_flight(&start, &one)[0].repo, "a/good");
    assert_eq!(ambiguous_ids(&start, &two), vec!["good#2"]);
    let ended = vec![
        start[0].clone(),
        json!({"event":"end","id":"good#2","machine":"m1"}),
    ];
    assert!(ambiguous_ids(&ended, &two).is_empty());
}

#[test]
fn owner_qualified_id_is_marked_and_not_ambiguous() {
    let two = vec!["a/good".to_string(), "b/good".to_string()];
    let jobs = in_flight(
        &[json!({"event":"start","id":"a/good#2","lane":"qwen"})],
        &two,
    );
    assert_eq!(jobs.len(), 1);
    assert_eq!((jobs[0].repo.as_str(), jobs[0].number), ("a/good", 2));
    assert!(ambiguous_ids(
        &[json!({"event":"start","id":"a/good#2","lane":"qwen"})],
        &two
    )
    .is_empty());
}

#[test]
fn sky_and_star_warn_without_marking_either_repo() {
    let dir = data_dir("views");
    save_two_owners(&dir);
    let ledger = dir.join("jobs.jsonl");
    std::fs::write(
        &ledger,
        format!(
            "{}\n",
            json!({"event":"start","id":"good#2","lane":"qwen","machine":"m1"})
        ),
    )
    .unwrap();
    let files = [ledger];

    let sky = switchboard_core::read::sky::load(&dir, Some(&files), NOW).unwrap();
    assert_eq!(sky.warnings.len(), 1);
    assert_eq!(sky.warnings[0].file, "good#2");
    assert!(sky.warnings[0]
        .reason
        .ends_with("the job is marked on neither"));
    for c in &sky.model.unwrap().constellations {
        for f in &c.features {
            assert!(f.stars.iter().all(|s| !s.in_flight && s.job.is_none()));
        }
    }
    let s2 = switchboard_core::read::star::load(&dir, Some(&files), "a/good", 2).unwrap();
    assert_eq!(s2.star.unwrap().job, Some(None));
    assert_eq!(s2.warnings.len(), 1);
    assert_eq!(s2.warnings[0].file, "good#2");
    let s3 = switchboard_core::read::star::load(&dir, Some(&files), "a/good", 3).unwrap();
    assert_eq!(s3.star.unwrap().job, Some(None));
    assert!(s3.warnings.is_empty());
}
