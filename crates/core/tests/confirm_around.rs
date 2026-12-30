//! GH-3: `reread_around` runs only the post-write re-read inside `around`, never the action.

use std::cell::RefCell;
use std::path::PathBuf;
use switchboard_core::backup::{IssuesReport, Made, RestoreReport};
use switchboard_core::confirm::{confirm_into_reading, reread_around, Actions, Done, HELD_ACTION};
use switchboard_core::github::archive::Archived;
use switchboard_core::rules::{Caller, Face, GuardedAction};
use switchboard_core::waiting::{guarded_item, LocalItems, Source};
use switchboard_core::CoreError;

const REPO: &str = "owner/alpha";
const NEW: &str = "owner/alpha-copy";

fn delete() -> GuardedAction {
    GuardedAction::DeleteRepo { repo: REPO.into() }
}
fn restore() -> GuardedAction {
    GuardedAction::RestoreOverLive { repo: REPO.into() }
}

fn seeded(name: &str, action: &GuardedAction) -> (PathBuf, String) {
    let data: PathBuf =
        std::env::temp_dir().join(format!("sb-around-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    let request = match action {
        GuardedAction::DeleteRepo { repo } => format!("archive {repo}"),
        GuardedAction::RestoreOverLive { repo } => format!("restore over {repo}"),
        GuardedAction::Merge { repo, pr } => format!("merge {repo}#{pr}"),
    };
    let item = guarded_item(
        action,
        &format!("I was asked from the CLI to {request}"),
        1_794_121_200,
    );
    let Source::GuardedAction { text } = item.source.clone() else {
        panic!("not a guarded request")
    };
    LocalItems::new(&data).add(item).unwrap();
    (data, text)
}

fn waiting(data: &std::path::Path) -> Vec<String> {
    LocalItems::new(data)
        .load()
        .unwrap()
        .into_iter()
        .map(|i| i.action)
        .collect()
}

struct Fake {
    log: RefCell<Vec<String>>,
    archived: Result<Archived, CoreError>,
    report: Result<RestoreReport, CoreError>,
    reread: Result<(), CoreError>,
}

impl Default for Fake {
    fn default() -> Self {
        Self {
            log: RefCell::new(Vec::new()),
            archived: Ok(Archived::Now),
            report: Ok(RestoreReport::default()),
            reread: Ok(()),
        }
    }
}

impl Fake {
    fn confirm(
        &self,
        data: &std::path::Path,
        text: &str,
        typed: &str,
        into: Option<&str>,
    ) -> Result<Done, CoreError> {
        let app = Caller {
            face: Face::Gui,
            role: None,
            in_job_worktree: false,
            confirmed_in_app: true,
        };
        let ran = |line: String| self.log.borrow_mut().push(line);
        let around = |run: &mut dyn FnMut() -> Result<(), CoreError>| {
            ran("around enter".to_string());
            let result = run();
            ran("around leave".to_string());
            result
        };
        let reread = |repo: &str| {
            ran(format!("read {repo}"));
            self.reread.clone()
        };
        let after_write = reread_around(&around, &reread);
        confirm_into_reading(
            data,
            text,
            typed,
            into,
            &app,
            &Actions {
                restore: &|_, repo, _| {
                    ran(format!("restore {repo}"));
                    self.report.clone()
                },
                archive: &|_, repo| {
                    ran(format!("archive {repo}"));
                    self.archived.clone()
                },
                restore_new: &|_, repo, new, _| {
                    ran(format!("restore {repo} into {new}"));
                    self.report.clone()
                },
            },
            &after_write,
        )
    }
    fn ran(&self) -> Vec<String> {
        self.log.borrow().clone()
    }
}

fn held() -> RestoreReport {
    RestoreReport {
        issues: IssuesReport {
            comments_waiting: 1,
            ..Default::default()
        },
        made: Made::default(),
        ..Default::default()
    }
}

#[test]
fn archive_enters_and_leaves_around_only_for_the_reread() {
    let (data, text) = seeded("archive", &delete());
    let fake = Fake::default();
    fake.confirm(&data, &text, REPO, None).unwrap();
    assert_eq!(
        fake.ran(),
        [
            "archive owner/alpha",
            "around enter",
            "read owner/alpha",
            "around leave"
        ]
    );
}

#[test]
fn restore_over_live_wraps_only_the_reread_on_whole_and_held_passes() {
    let (data, text) = seeded("restore", &restore());
    let fake = Fake {
        report: Ok(held()),
        ..Default::default()
    };
    fake.confirm(&data, &text, REPO, None).unwrap();
    assert_eq!(waiting(&data), [HELD_ACTION]);
    assert_eq!(
        fake.ran(),
        [
            "restore owner/alpha",
            "around enter",
            "read owner/alpha",
            "around leave"
        ]
    );
    fake.confirm(&data, &text, REPO, None).unwrap();
    assert_eq!(
        fake.ran(),
        [
            "restore owner/alpha",
            "around enter",
            "read owner/alpha",
            "around leave",
            "restore owner/alpha",
            "around enter",
            "read owner/alpha",
            "around leave",
        ]
    );
}

#[test]
fn refusal_and_restore_into_new_repo_never_enter_around() {
    let (data, text) = seeded("refused", &delete());
    let fake = Fake::default();
    assert!(matches!(
        fake.confirm(&data, &text, "owner/other", None),
        Err(CoreError::Refused(_))
    ));
    assert!(fake.ran().is_empty());

    let (data, text) = seeded("new", &restore());
    let fake = Fake::default();
    fake.confirm(&data, &text, REPO, Some(NEW)).unwrap();
    assert_eq!(fake.ran(), ["restore owner/alpha into owner/alpha-copy"]);
}

#[test]
fn reread_error_passes_through_around_and_around_leaves_before_return() {
    let err = CoreError::GitHub("read failed".to_string());
    let log = RefCell::new(Vec::new());
    let around = |run: &mut dyn FnMut() -> Result<(), CoreError>| {
        log.borrow_mut().push("around enter");
        let res = run();
        log.borrow_mut().push("around leave");
        res
    };
    let reread = |_: &str| {
        log.borrow_mut().push("read");
        Err(err.clone())
    };
    let wrapped = reread_around(&around, &reread);
    assert_eq!(wrapped(REPO), Err(err.clone()));
    assert_eq!(*log.borrow(), ["around enter", "read", "around leave"]);

    let (data, text) = seeded("reread-err", &delete());
    let fake = Fake {
        reread: Err(CoreError::GitHub("read failed".to_string())),
        ..Default::default()
    };
    let done = fake.confirm(&data, &text, REPO, None).unwrap();
    assert!(done.cleared);
    assert_eq!(
        fake.ran(),
        [
            "archive owner/alpha",
            "around enter",
            "read owner/alpha",
            "around leave"
        ]
    );
}
