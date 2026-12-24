//! GH-3: a confirmed archive, and a confirmed restore over the live repo, re-read that repo
//! right after. The re-read and the actions are closures here; no test reaches GitHub.

use std::cell::RefCell;
use std::path::PathBuf;
use switchboard_core::backup::{IssuesReport, Made, RestoreReport};
use switchboard_core::confirm::{confirm_into_reading, Actions, Done, HELD_ACTION};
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

/// A data folder holding the request for `action`, and the request's text.
fn seeded(name: &str, action: &GuardedAction) -> (PathBuf, String) {
    let data: PathBuf =
        std::env::temp_dir().join(format!("sb-reread-{name}-{}", std::process::id()));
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
        panic!("not a guarded request");
    };
    LocalItems::new(&data).add(item).unwrap();
    (data, text)
}

fn waiting(data: &std::path::Path) -> Vec<String> {
    let items = LocalItems::new(data).load().unwrap();
    items.into_iter().map(|i| i.action).collect()
}

/// What ran, in order, and what each stand-in answers.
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
            &|repo| {
                ran(format!("read {repo}"));
                self.reread.clone()
            },
        )
    }

    fn ran(&self) -> Vec<String> {
        self.log.borrow().clone()
    }
}

/// A restore that held a comment back, so its item stays.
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
fn an_archive_reads_the_archived_repo_once_after_it() {
    let (data, text) = seeded("archive", &delete());
    let fake = Fake::default();
    fake.confirm(&data, &text, REPO, None).unwrap();
    assert_eq!(fake.ran(), ["archive owner/alpha", "read owner/alpha"]);
}

#[test]
fn a_restore_over_live_reads_the_repo_once_whole_and_held() {
    let (data, text) = seeded("restore", &restore());
    let fake = Fake {
        report: Ok(held()),
        ..Default::default()
    };
    fake.confirm(&data, &text, REPO, None).unwrap();
    assert_eq!(waiting(&data), [HELD_ACTION]);
    assert_eq!(fake.ran(), ["restore owner/alpha", "read owner/alpha"]);
    // The second confirm, of what was held back, writes to the live repo too.
    fake.confirm(&data, &text, REPO, None).unwrap();
    assert_eq!(fake.ran().len(), 4);
    assert_eq!(fake.ran()[3], "read owner/alpha");
}

#[test]
fn a_failed_restore_over_live_still_reads_the_repo_and_returns_its_error() {
    let (data, text) = seeded("failed", &restore());
    let error = CoreError::GitHub("boom".to_string());
    let fake = Fake {
        report: Err(error.clone()),
        reread: Err(CoreError::GitHub("no read".to_string())),
        ..Default::default()
    };
    let before = waiting(&data);
    assert_eq!(fake.confirm(&data, &text, REPO, None), Err(error));
    assert_eq!(fake.ran(), ["restore owner/alpha", "read owner/alpha"]);
    assert_eq!(waiting(&data), before);
}

#[test]
fn a_refusal_an_old_archive_and_a_restore_into_a_new_repo_read_nothing() {
    let (data, text) = seeded("refused", &delete());
    let fake = Fake::default();
    assert!(matches!(
        fake.confirm(&data, &text, "owner/other", None),
        Err(CoreError::Refused(_))
    ));
    assert!(fake.ran().is_empty());

    let (data, text) = seeded("already", &delete());
    let fake = Fake {
        archived: Ok(Archived::Already),
        ..Default::default()
    };
    fake.confirm(&data, &text, REPO, None).unwrap();
    assert_eq!(fake.ran(), ["archive owner/alpha"]);

    let (data, text) = seeded("new", &restore());
    let fake = Fake::default();
    fake.confirm(&data, &text, REPO, Some(NEW)).unwrap();
    assert_eq!(fake.ran(), ["restore owner/alpha into owner/alpha-copy"]);
}

#[test]
fn a_failed_read_leaves_done_and_the_cleared_item_as_before() {
    for (name, action) in [("unread-a", delete()), ("unread-r", restore())] {
        let (data, text) = seeded(name, &action);
        let read = Fake::default().confirm(&data, &text, REPO, None).unwrap();

        let (data, text) = seeded(name, &action);
        let fake = Fake {
            reread: Err(CoreError::GitHub("no read".to_string())),
            ..Default::default()
        };
        let done = fake.confirm(&data, &text, REPO, None).unwrap();
        assert_eq!(done, read, "{name}");
        assert!(done.cleared, "{name}");
        assert!(waiting(&data).is_empty(), "{name}");
        assert_eq!(fake.ran().len(), 2, "{name}");
    }
}
