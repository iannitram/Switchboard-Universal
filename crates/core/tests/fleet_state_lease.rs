use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Barrier};

use switchboard_core::unit::lease::{LeaseOutcome, LeaseStore, TreeEdit, FLEET_STATE_BRANCH};

fn tmp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("sb-lease-tx-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {:?} failed: {}",
        args,
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

/// Create a bare remote with an initial commit on `fleet-state` containing `seed/keep.txt`.
fn seed_remote(dir: &Path) -> (PathBuf, String) {
    let bare = dir.join("remote.git");
    std::fs::create_dir_all(&bare).unwrap();
    git(&bare, &["init", "--bare", "--quiet"]);

    let work = dir.join("seed");
    std::fs::create_dir_all(&work).unwrap();
    git(&work, &["init", "--quiet"]);
    git(&work, &["config", "user.name", "test"]);
    git(&work, &["config", "user.email", "test@example.com"]);
    git(&work, &["checkout", "-b", FLEET_STATE_BRANCH]);
    std::fs::create_dir_all(work.join("seed")).unwrap();
    std::fs::write(work.join("seed/keep.txt"), b"original\n").unwrap();
    git(&work, &["add", "."]);
    git(&work, &["commit", "--quiet", "-m", "seed"]);
    git(
        &work,
        &[
            "push",
            "--quiet",
            bare.to_str().unwrap(),
            FLEET_STATE_BRANCH,
        ],
    );
    let head = git(&work, &["rev-parse", "HEAD"]);
    (bare, head)
}

#[test]
fn multi_file_atomic_commit_has_single_parent_and_preserves_unrelated_files() {
    let dir = tmp_dir("atomic");
    let (remote, seed_sha) = seed_remote(&dir);
    let store = LeaseStore::fleet_state(remote.to_str().unwrap(), dir.join("scratch"));

    let outcome = store
        .transact(
            &[
                TreeEdit::CreateExclusive {
                    path: "claims/o/r/1.json".into(),
                    content: br#"{"unit":"o/r#1"}"#.to_vec(),
                },
                TreeEdit::Upsert {
                    path: "bugs/inbox/b1.json".into(),
                    content: br#"{"id":"b1"}"#.to_vec(),
                },
            ],
            "claim and file bug",
            Some("tx-1"),
        )
        .unwrap();

    let commit_sha = match outcome {
        LeaseOutcome::Committed {
            base_sha,
            commit_sha,
            ..
        } => {
            assert_eq!(base_sha, seed_sha);
            commit_sha
        }
        other => panic!("expected Committed, got {other:?}"),
    };

    let parents = git(&remote, &["show", "-s", "--format=%P", &commit_sha]);
    assert_eq!(parents, seed_sha, "commit must have single parent B");

    assert_eq!(
        store.read_file("seed/keep.txt").unwrap().unwrap().1,
        b"original\n"
    );
    assert_eq!(
        store.read_file("claims/o/r/1.json").unwrap().unwrap().1,
        br#"{"unit":"o/r#1"}"#
    );
    assert_eq!(
        store.read_file("bugs/inbox/b1.json").unwrap().unwrap().1,
        br#"{"id":"b1"}"#
    );
}

#[test]
fn create_exclusive_conflicts_on_existing_file_ancestor_blob_and_directory() {
    let dir = tmp_dir("conflicts");
    let (remote, _) = seed_remote(&dir);
    let store = LeaseStore::fleet_state(remote.to_str().unwrap(), dir.join("scratch"));

    // Existing file
    let existing = store
        .transact(
            &[TreeEdit::CreateExclusive {
                path: "seed/keep.txt".into(),
                content: b"new".to_vec(),
            }],
            "collide file",
            None,
        )
        .unwrap();
    assert!(matches!(existing, LeaseOutcome::Conflict { .. }));

    // Ancestor segment is a file blob
    let ancestor = store
        .transact(
            &[TreeEdit::CreateExclusive {
                path: "seed/keep.txt/child.json".into(),
                content: b"new".to_vec(),
            }],
            "collide ancestor",
            None,
        )
        .unwrap();
    assert!(matches!(ancestor, LeaseOutcome::Conflict { .. }));

    // Target path is an existing directory tree
    let directory = store
        .transact(
            &[TreeEdit::CreateExclusive {
                path: "seed".into(),
                content: b"new".to_vec(),
            }],
            "collide dir",
            None,
        )
        .unwrap();
    assert!(matches!(directory, LeaseOutcome::Conflict { .. }));
}

#[test]
fn concurrent_writes_to_different_paths_both_succeed() {
    let dir = tmp_dir("diff-paths");
    let (remote, _) = seed_remote(&dir);
    let barrier = Arc::new(Barrier::new(2));

    let s1 = LeaseStore::fleet_state(remote.to_str().unwrap(), dir.join("scratch-1"));
    let s2 = LeaseStore::fleet_state(remote.to_str().unwrap(), dir.join("scratch-2"));
    let b1 = Arc::clone(&barrier);
    let b2 = Arc::clone(&barrier);

    let t1 = std::thread::spawn(move || {
        b1.wait();
        s1.transact(
            &[TreeEdit::CreateExclusive {
                path: "claims/o/r/1.json".into(),
                content: b"one".to_vec(),
            }],
            "write claim 1",
            None,
        )
        .unwrap()
    });
    let t2 = std::thread::spawn(move || {
        b2.wait();
        s2.transact(
            &[TreeEdit::CreateExclusive {
                path: "bugs/inbox/b1.json".into(),
                content: b"bug".to_vec(),
            }],
            "write bug 1",
            None,
        )
        .unwrap()
    });

    assert!(matches!(t1.join().unwrap(), LeaseOutcome::Committed { .. }));
    assert!(matches!(t2.join().unwrap(), LeaseOutcome::Committed { .. }));

    let reader = LeaseStore::fleet_state(remote.to_str().unwrap(), dir.join("scratch-r"));
    assert_eq!(
        reader.read_file("claims/o/r/1.json").unwrap().unwrap().1,
        b"one"
    );
    assert_eq!(
        reader.read_file("bugs/inbox/b1.json").unwrap().unwrap().1,
        b"bug"
    );
}

#[test]
fn concurrent_writes_to_same_exclusive_path_yield_one_winner() {
    let dir = tmp_dir("same-path");
    let (remote, _) = seed_remote(&dir);
    let barrier = Arc::new(Barrier::new(2));

    let s1 = LeaseStore::fleet_state(remote.to_str().unwrap(), dir.join("scratch-1"));
    let s2 = LeaseStore::fleet_state(remote.to_str().unwrap(), dir.join("scratch-2"));
    let b1 = Arc::clone(&barrier);
    let b2 = Arc::clone(&barrier);

    let t1 = std::thread::spawn(move || {
        b1.wait();
        s1.transact(
            &[TreeEdit::CreateExclusive {
                path: "claims/o/r/99.json".into(),
                content: b"worker-1".to_vec(),
            }],
            "worker 1",
            None,
        )
        .unwrap()
    });
    let t2 = std::thread::spawn(move || {
        b2.wait();
        s2.transact(
            &[TreeEdit::CreateExclusive {
                path: "claims/o/r/99.json".into(),
                content: b"worker-2".to_vec(),
            }],
            "worker 2",
            None,
        )
        .unwrap()
    });

    let outcomes = [t1.join().unwrap(), t2.join().unwrap()];
    let committed = outcomes
        .iter()
        .filter(|o| matches!(o, LeaseOutcome::Committed { .. }))
        .count();
    let conflicts = outcomes
        .iter()
        .filter(|o| matches!(o, LeaseOutcome::Conflict { .. }))
        .count();
    assert_eq!(committed, 1);
    assert_eq!(conflicts, 1);
}

#[test]
fn delete_if_present_checks_expected_bytes() {
    let dir = tmp_dir("delete");
    let (remote, _) = seed_remote(&dir);
    let store = LeaseStore::fleet_state(remote.to_str().unwrap(), dir.join("scratch"));

    let mismatch = store
        .transact(
            &[TreeEdit::DeleteIfPresent {
                path: "seed/keep.txt".into(),
                expected: Some(b"wrong\n".to_vec()),
            }],
            "wrong bytes",
            None,
        )
        .unwrap();
    assert!(matches!(mismatch, LeaseOutcome::Conflict { .. }));

    let ok = store
        .transact(
            &[TreeEdit::DeleteIfPresent {
                path: "seed/keep.txt".into(),
                expected: Some(b"original\n".to_vec()),
            }],
            "right bytes",
            None,
        )
        .unwrap();
    assert!(matches!(ok, LeaseOutcome::Committed { .. }));
    assert!(store.read_file("seed/keep.txt").unwrap().is_none());
}

#[test]
fn lost_reply_with_same_tx_token_reconciles() {
    let dir = tmp_dir("reconcile");
    let (remote, _) = seed_remote(&dir);
    let store = LeaseStore::fleet_state(remote.to_str().unwrap(), dir.join("scratch"));

    let first = store
        .transact(
            &[TreeEdit::CreateExclusive {
                path: "claims/o/r/7.json".into(),
                content: b"held".to_vec(),
            }],
            "claim 7",
            Some("tx-lost-reply"),
        )
        .unwrap();
    let first_sha = match first {
        LeaseOutcome::Committed { commit_sha, .. } => commit_sha,
        other => panic!("expected Committed, got {other:?}"),
    };

    let replay = store
        .transact(
            &[TreeEdit::CreateExclusive {
                path: "claims/o/r/7.json".into(),
                content: b"held".to_vec(),
            }],
            "claim 7",
            Some("tx-lost-reply"),
        )
        .unwrap();
    match replay {
        LeaseOutcome::Reconciled { commit_sha, .. } => assert_eq!(commit_sha, first_sha),
        other => panic!("expected Reconciled, got {other:?}"),
    }
}
