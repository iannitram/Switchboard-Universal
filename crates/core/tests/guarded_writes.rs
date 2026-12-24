//! The guarded-write module (`guarded`): repo resolution and the guard sequence, against a fake
//! `GuardedWrites` and a temp app data folder.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use switchboard_core::github::snapshot::{RepoSnapshot, SnapshotStore};
use switchboard_core::guarded::{self, Asked, GuardedWrites};
use switchboard_core::rules::{self, Caller, Face, GuardedAction, Role};
use switchboard_core::settings::Settings;
use switchboard_core::waiting::{guarded_item, Item, LocalItems, Source};
use switchboard_core::{CoreError, ErrorBody, ErrorCode};

const NOW: i64 = 1_000_000;

/// An app data folder of this test's own, removed when the test ends.
struct Data(PathBuf);

impl Data {
    fn new(tag: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "sb-guarded-{tag}-{}",
            switchboard_core::lock::run_tag()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn save(&self, repo: &str) {
        SnapshotStore::new(&self.0)
            .save(&RepoSnapshot {
                repo: repo.to_string(),
                ..Default::default()
            })
            .unwrap();
    }

    fn corrupt(&self, repo: &str) {
        let file = SnapshotStore::new(&self.0).path_for(repo);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, "not json").unwrap();
    }
}

impl Drop for Data {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Records every call; knows `o/r` by either spelling.
#[derive(Default)]
struct Fake {
    merged: RefCell<Vec<(String, u64)>>,
    filed: RefCell<Vec<Item>>,
    asked: Cell<usize>,
    merge_error: Option<CoreError>,
    file_error: Option<CoreError>,
    repo_error: Option<CoreError>,
}

impl GuardedWrites for Fake {
    fn merge(&self, repo: &str, pr: u64) -> Result<(), CoreError> {
        self.merged.borrow_mut().push((repo.to_string(), pr));
        self.merge_error.clone().map_or(Ok(()), Err)
    }

    fn file(&self, item: Item) -> Result<(), CoreError> {
        self.filed.borrow_mut().push(item);
        self.file_error.clone().map_or(Ok(()), Err)
    }

    fn full_repo(&self, repo: &str) -> Result<Option<String>, CoreError> {
        self.asked.set(self.asked.get() + 1);
        if let Some(e) = &self.repo_error {
            return Err(e.clone());
        }
        Ok(guarded::resolve_repo(repo, ["o/r"])?.map(str::to_string))
    }
}

impl Fake {
    fn untouched(&self) -> bool {
        self.merged.borrow().is_empty() && self.filed.borrow().is_empty() && self.asked.get() == 0
    }
}

fn caller(face: Face, role: Option<Role>) -> Caller {
    Caller {
        face,
        role,
        in_job_worktree: false,
        confirmed_in_app: false,
    }
}

fn merge(repo: &str) -> GuardedAction {
    GuardedAction::Merge {
        repo: repo.to_string(),
        pr: 7,
    }
}

fn archive(repo: &str) -> GuardedAction {
    GuardedAction::DeleteRepo {
        repo: repo.to_string(),
    }
}

fn restore(repo: &str) -> GuardedAction {
    GuardedAction::RestoreOverLive {
        repo: repo.to_string(),
    }
}

fn refused(text: &str) -> CoreError {
    CoreError::Refused(text.to_string())
}

#[test]
fn resolve_repo_takes_a_whole_name_or_a_bare_name_with_one_owner() {
    let known = ["owner/alpha", "aaa/alpha", "owner/beta", "owner/beta"];
    let resolve = |repo| guarded::resolve_repo(repo, known);
    assert_eq!(resolve("owner/alpha"), Ok(Some("owner/alpha")));
    // Listed twice, counted once.
    assert_eq!(resolve("beta"), Ok(Some("owner/beta")));
    assert_eq!(resolve("x/alpha"), Ok(None));
    assert_eq!(resolve("gamma"), Ok(None));
    assert_eq!(
        resolve("alpha"),
        Err(refused(
            "alpha matches aaa/alpha and owner/alpha; name it as <owner>/alpha"
        ))
    );
}

#[test]
fn repo_known_takes_a_whole_name_or_a_bare_name() {
    let known = ["owner/alpha".to_string()];
    assert!(guarded::repo_known("owner/alpha", &known));
    assert!(guarded::repo_known("alpha", &known));
    assert!(!guarded::repo_known("x/alpha", &known));
    assert!(!guarded::repo_known("beta", &known));
}

#[test]
fn another_repos_unreadable_snapshot_does_not_refuse() {
    let data = Data::new("other");
    data.save("o/r");
    data.corrupt("o/broken");
    for repo in ["r", "o/r"] {
        assert_eq!(
            guarded::full_repo(&data.0, repo),
            Ok(Some("o/r".to_string()))
        );
    }
    let snaps = guarded::snapshots_for(&SnapshotStore::new(&data.0), "r").unwrap();
    assert_eq!(snaps.len(), 1);
    assert_eq!(snaps[0].repo, "o/r");
}

#[test]
fn an_unreadable_snapshot_that_could_be_the_repo_refuses() {
    let data = Data::new("asked");
    // Another owner's repo of the same name reads; it must not be picked.
    data.save("aaa/r");
    data.corrupt("o/r");
    for repo in ["r", "o/r"] {
        match guarded::full_repo(&data.0, repo) {
            Err(CoreError::Refused(why)) => {
                assert!(why.ends_with("; run switchboard refresh"), "{why}")
            }
            other => panic!("{repo}: not refused: {other:?}"),
        }
    }
}

#[test]
fn a_snapshot_folder_that_cannot_be_listed_passes_through() {
    let data = Data::new("unlisted");
    std::fs::write(data.0.join("snapshot"), "a file, not a folder").unwrap();
    assert!(matches!(
        guarded::full_repo(&data.0, "r"),
        Err(CoreError::Io(_))
    ));
}

#[test]
fn request_text_is_the_guards_words() {
    assert_eq!(guarded::request_text(&merge("o/r")), "merge o/r#7");
    assert_eq!(guarded::request_text(&archive("o/r")), "archive o/r");
    assert_eq!(guarded::request_text(&restore("o/r")), "restore over o/r");
}

#[test]
fn resolve_never_asks_about_a_merge() {
    let fake = Fake::default();
    for as_written in [false, true] {
        assert_eq!(
            guarded::resolve(merge("gone"), as_written, &fake),
            Ok(Some(merge("gone")))
        );
    }
    assert_eq!(fake.asked.get(), 0);
}

#[test]
fn resolve_names_the_full_repo_or_nothing() {
    let fake = Fake::default();
    assert_eq!(
        guarded::resolve(archive("r"), false, &fake),
        Ok(Some(archive("o/r")))
    );
    assert_eq!(
        guarded::resolve(restore("r"), true, &fake),
        Ok(Some(restore("o/r")))
    );
    assert_eq!(guarded::resolve(archive("x/y"), false, &fake), Ok(None));
    assert_eq!(guarded::resolve(archive("y"), false, &fake), Ok(None));
    assert_eq!(
        guarded::resolve(restore("x/y"), true, &fake),
        Ok(Some(restore("x/y")))
    );
    assert_eq!(guarded::resolve(archive("y"), true, &fake), Ok(None));

    let failing = Fake {
        repo_error: Some(refused("cannot tell")),
        ..Default::default()
    };
    assert_eq!(
        guarded::resolve(archive("x/y"), true, &failing),
        Err(refused("cannot tell"))
    );
}

#[test]
fn ask_calls_nothing_inside_a_job_worktree() {
    let fake = Fake::default();
    let inside = Caller {
        in_job_worktree: true,
        ..caller(Face::Cli, Some(Role::ProjectManager))
    };
    for action in [merge("o/r"), archive("o/r"), restore("o/r")] {
        match guarded::ask(&inside, &action, "the CLI", NOW, &fake) {
            Err(CoreError::Refused(why)) => {
                assert!(rules::is_job_worktree_refusal(&why), "{why}")
            }
            other => panic!("not refused: {other:?}"),
        }
    }
    assert!(fake.untouched());
}

#[test]
fn ask_merges_once_with_the_project_manager_role_only() {
    let fake = Fake::default();
    let pm = caller(Face::Cli, Some(Role::ProjectManager));
    assert_eq!(
        guarded::ask(&pm, &merge("r"), "the CLI", NOW, &fake),
        Ok(Asked::Merged)
    );
    assert_eq!(*fake.merged.borrow(), [("r".to_string(), 7)]);
    assert!(fake.filed.borrow().is_empty());

    let failing = Fake {
        merge_error: Some(refused("CI is red")),
        ..Default::default()
    };
    assert_eq!(
        guarded::ask(&pm, &merge("r"), "the CLI", NOW, &failing),
        Err(refused("CI is red"))
    );

    let other = Fake::default();
    for face in [Face::Cli, Face::Mcp] {
        assert_eq!(
            guarded::ask(&caller(face, None), &merge("r"), "MCP", NOW, &other),
            Err(refused(
                "merge r#7: only the project-manager role may merge"
            ))
        );
    }
    assert!(other.untouched());
}

#[test]
fn ask_runs_no_archive_or_restore_the_guard_allows() {
    let fake = Fake::default();
    let app = Caller {
        confirmed_in_app: true,
        ..caller(Face::Gui, None)
    };
    assert_eq!(
        guarded::ask(&app, &archive("o/r"), "the app", NOW, &fake),
        Err(refused("archive o/r: needs a confirm in the app"))
    );
    assert!(fake.untouched());
}

#[test]
fn ask_files_an_archive_or_restore_from_the_cli_and_mcp() {
    for (face, from) in [(Face::Cli, "the CLI"), (Face::Mcp, "MCP")] {
        for (action, what) in [
            (archive("o/r"), "archive o/r"),
            (restore("o/r"), "restore over o/r"),
        ] {
            let fake = Fake::default();
            assert_eq!(
                guarded::ask(&caller(face, None), &action, from, NOW, &fake),
                Ok(Asked::Waiting {
                    refusal: format!("{what}: needs a confirm in the app"),
                    filed: Ok(()),
                })
            );
            let filed = fake.filed.borrow();
            assert_eq!(filed.len(), 1);
            assert_eq!(
                filed[0].source,
                Source::GuardedAction {
                    text: format!("I was asked from {from} to {what}")
                }
            );
            assert_eq!(filed[0].link, "https://github.com/o/r");
            assert_eq!(filed[0].since, NOW);
        }
    }
}

#[test]
fn ask_carries_a_filing_error_beside_the_guards_text() {
    let fake = Fake {
        file_error: Some(CoreError::Io("disk full".to_string())),
        ..Default::default()
    };
    assert_eq!(
        guarded::ask(
            &caller(Face::Cli, None),
            &archive("o/r"),
            "the CLI",
            NOW,
            &fake
        ),
        Ok(Asked::Waiting {
            refusal: "archive o/r: needs a confirm in the app".to_string(),
            filed: Err(CoreError::Io("disk full".to_string())),
        })
    );
}

#[test]
fn filing_twice_keeps_one_item_that_links_to_the_pr() {
    let data = Data::new("file");
    let first = guarded_item(&merge("o/r"), "I was asked from MCP to merge o/r#7", NOW);
    let mut again = first.clone();
    again.since = NOW + 60;
    guarded::file(&data.0, first.clone()).unwrap();
    guarded::file(&data.0, again).unwrap();
    let items = LocalItems::new(&data.0).load().unwrap();
    assert_eq!(items, [first]);
    assert_eq!(items[0].link, "https://github.com/o/r/pull/7");
}

#[test]
fn confirm_restore_new_needs_a_waiting_request() {
    let data = Data::new("confirm");
    let done = guarded::confirm_restore_new(
        &Settings::default(),
        &data.0,
        "o/r",
        "o/new",
        &caller(Face::Cli, None),
    );
    assert_eq!(
        done,
        Err(refused(
            "restore over o/r: no such request is waiting on you; nothing was changed"
        ))
    );
}

#[test]
fn confirm_restore_new_goes_through_the_guard_with_the_caller_and_the_new_repo() {
    let data = Data::new("confirm-guard");
    let asked = guarded_item(
        &restore("o/r"),
        "I was asked from the CLI to restore over o/r",
        NOW,
    );
    guarded::file(&data.0, asked.clone()).unwrap();
    let typed = Caller {
        confirmed_in_app: true,
        ..caller(Face::Cli, None)
    };
    let confirm = |who: &Caller, into: &str| {
        guarded::confirm_restore_new(&Settings::default(), &data.0, "o/r", into, who)
    };
    let inside = Caller {
        in_job_worktree: true,
        ..typed.clone()
    };
    match confirm(&inside, "o/new") {
        Err(CoreError::Refused(why)) => assert!(rules::is_job_worktree_refusal(&why), "{why}"),
        other => panic!("not refused: {other:?}"),
    }
    let needs_app = Err(refused("restore over o/r: needs a confirm in the app"));
    for who in [
        caller(Face::Cli, None),
        Caller {
            role: Some(Role::ProjectManager),
            ..typed.clone()
        },
        Caller {
            face: Face::Mcp,
            ..typed.clone()
        },
    ] {
        assert_eq!(confirm(&who, "o/new"), needs_app, "{who:?}");
    }
    // The new repo's name reaches the confirm: the repo itself is turned down.
    assert_eq!(
        confirm(&typed, "o/r"),
        Err(refused(
            "restore over o/r: o/r is the repo itself; a restore to a new private repo needs \
             another name; nothing was changed"
        ))
    );
    // Allowed, the restore is reached and stops at the settings: no backup folder is set.
    assert_eq!(
        confirm(&typed, "o/new"),
        Err(CoreError::MissingPath("nextcloud_backups"))
    );
    assert_eq!(LocalItems::new(&data.0).load().unwrap(), [asked]);
}

#[test]
fn the_trait_defaults_refuse() {
    let fake = Fake::default();
    let who = caller(Face::Cli, None);
    let none = Err(refused("no Waiting on you list here"));
    assert_eq!(fake.drop_requests(&archive("o/r"), &who), none);
    assert_eq!(fake.confirm_restore_new("o/r", "o/new", &who), none);
}

#[test]
fn an_unknown_folder_is_a_missing_setting() {
    for (folder, name) in [
        (guarded::DATA_FOLDER, "the app data folder"),
        (guarded::CONFIG_FOLDER, "the app config folder"),
    ] {
        let body = ErrorBody::from(&CoreError::MissingPath(folder));
        assert_eq!(body.code, ErrorCode::SettingMissing);
        assert_eq!(body.reason.as_deref(), Some(name));
    }
}
