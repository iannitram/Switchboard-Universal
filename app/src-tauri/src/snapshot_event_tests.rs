// Tests for the `snapshot` event after a write (GH-3).
// `commands.rs` takes it in with `#[cfg(test)] #[path = "snapshot_event_tests.rs"] mod snapshot_event_tests;`.
use super::*;
use switchboard_core::autopilot::run::{MergedRow, PassReport};

#[test]
fn a_request_names_its_repo_in_its_last_word() {
    for text in [
        "the CLI asked to archive owner/app",
        "MCP asked to restore over owner/app",
    ] {
        assert_eq!(repos_written(text), vec!["owner/app".to_string()], "{text}");
    }
}

#[test]
fn a_last_word_that_is_not_one_repo_names_none() {
    for text in [
        "asked to archive app",
        "asked to archive a/owner/app",
        "asked to archive /app",
        "asked to archive owner/",
        "asked to archive /",
        "owner/app was asked",
        "",
        "   ",
    ] {
        assert!(repos_written(text).is_empty(), "{text:?}");
    }
}

fn report(repos: &[&str]) -> PassReport {
    PassReport {
        merged: repos
            .iter()
            .map(|repo| MergedRow {
                repo: repo.to_string(),
                prs: vec![1],
                closes: vec![],
            })
            .collect(),
        ..PassReport::default()
    }
}

#[test]
fn the_merged_repos_are_each_named_once_in_the_order_met() {
    let reports = [report(&["o/a", "o/b"]), report(&["o/a"])];
    assert_eq!(repos_merged(&reports), vec!["o/a", "o/b"]);
}

#[test]
fn reports_with_no_merged_row_name_no_repo() {
    assert!(repos_merged(&[report(&[]), report(&[])]).is_empty());
    assert!(repos_merged(&[]).is_empty());
}

#[test]
fn the_confirm_command_holds_the_github_lock_and_sends_the_event() {
    let source = include_str!("commands.rs");
    let from = source.find("pub fn confirm_guarded(").unwrap();
    let to = source.find("pub fn drop_guarded_at(").unwrap();
    let command = &source[from..to];
    // The lock is taken before the confirm runs; the event goes out after it.
    let lock = command.find("let _held = state.github.lock()").unwrap();
    let confirm = command.find("confirm_guarded_into_at(").unwrap();
    let event = command.find("SNAPSHOT_EVENT").unwrap();
    assert!(lock < confirm && confirm < event, "{command}");
}

#[test]
fn the_weekly_backup_lets_the_github_lock_go_before_it_starts() {
    let source = include_str!("main.rs");
    let from = source.find("backup: &|repos").unwrap();
    let backup = &source[from..];
    let release = backup.find("drop(held.take());").unwrap();
    let start = backup.find("backup_all_recorded(").unwrap();
    assert!(release < start);
}

#[test]
fn the_poll_thread_sends_the_event_again_after_the_passes_merge() {
    let source = include_str!("main.rs");
    assert_eq!(source.matches("commands::repos_merged(").count(), 1);
    assert_eq!(source.matches("emit(live::SNAPSHOT_EVENT").count(), 2);
}
