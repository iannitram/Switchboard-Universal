//! `waiting`: Waiting on you. One list of everything that needs me, each item with what, why,
//! where it came from, and one action (WAIT-1); ticking a CalDAV task marks it done (WAIT-2);
//! an item whose source clears drops at the next read (WAIT-3).
//!
//! `Source` names the kinds: CalDAV task (U7), needing-me issue or PR, review FAIL, ladder at
//! Fable, a PR with no PASS after 2 reviews, handoff, guarded action, IT ticket, refused backup, stale priority copy, pool edit
//! (U5) and a runner's owner step. `load` merges, newest first, the snapshot's items, the local
//! ones, the priority copy's and the runner's open steps (`runner_items`). Items no snapshot
//! holds are kept in `<data>/waiting/local.json` (`LocalItems`), and every change to it is one
//! read, change and write under the file's lock. A Claude handoff is added by `add_handoff`, or
//! by `add_chat_handoff` for a chat that moved, with its prompt kept in
//! `<data>/waiting/handoffs.json`, and taken out by `open_handoff` (FD-8). The prompt is kept
//! nowhere else and is never printed. A handoff leaves by being opened, or after
//! `HANDOFF_EXPIRY_DAYS` unopened: the reads leave it out and the next one kept removes it. No
//! face builds CalDAV items yet, and only tests call `tick_caldav` and `from_caldav`. An item's
//! `since` is the read that first showed it: `record_seen` keeps those times in
//! `<data>/waiting/seen.json` and `carry_seen` gives them back to a read (WAIT-3).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::clock::{Clock, SystemClock, UnixSeconds};
use crate::github::snapshot::{age_minutes, SnapshotStore};
use crate::github::RepoSnapshot;
use crate::it::IT_LABEL;
use crate::lock::FileLock;
use crate::rules::GuardedAction;
use crate::runner::waiting::{RunnerItems, WaitingItem};
use crate::sky::model::PRIORITY_FILE;
use crate::sky::priority::{self, PriorityCopy, STALE_DAYS};
use crate::CoreError;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Source {
    CalDavTask {
        uid: String,
    },
    /// An issue or PR carrying the label that marks it as needing me.
    NeedsMe {
        repo: String,
        number: u64,
    },
    /// A PR whose R25 review posted a FAIL without a fix.
    ReviewFail {
        repo: String,
        pr: u64,
    },
    /// A PR whose review ladder reached Fable.
    LadderAtFable {
        repo: String,
        pr: u64,
    },
    /// A PR with no PASS after its 2 reviews.
    LadderOut {
        repo: String,
        pr: u64,
    },
    /// A Claude handoff not yet opened (FD-8).
    Handoff {
        handoff_id: String,
    },
    /// A guarded action asked for from the CLI or MCP (CORE-3).
    GuardedAction {
        text: String,
    },
    /// An IT ticket that needs a setting, a delete or a credential. `repo` is `owner/name`; it is
    /// empty only in a file written before the field.
    ItTicket {
        #[serde(default)]
        repo: String,
        number: u64,
    },
    /// A backup BAK-2 refused.
    RefusedBackup {
        repo: String,
    },
    /// The priority copy is stale (SKY-9).
    StalePriority,
    /// A pool edit to land through review (U5).
    PoolEdit {
        pool: String,
    },
    /// A runner's open owner step, by the runner item's id.
    RunnerStep {
        id: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Item {
    pub what: String,
    pub why: String,
    pub source: Source,
    /// A link to the source (GitHub URL, `caldav:` uid, file path).
    pub link: String,
    /// The one action's label, e.g. "Mark done", "Open PR", "Open in Claude".
    pub action: String,
    pub since: UnixSeconds,
}

/// The label that marks an issue or PR as needing me.
pub const NEEDS_ME_LABEL: &str = "needs-ian";
/// The label AUTO-3 puts on a PR when the review ladder reaches Fable.
pub const AT_FABLE_LABEL: &str = "review:fable";

fn has_label(labels: &[String], label: &str) -> bool {
    labels.iter().any(|l| l == label)
}

/// WAIT-1: the items GitHub's snapshot gives (needing-me labels, review FAILs without a fix,
/// ladders at Fable), for every repo. A FAIL counts only while it names the PR's head: a
/// commit after it answered it (#342). An issue that needs me and is an IT ticket (`IT_LABEL`)
/// is the ticket's item only.
pub fn from_snapshots(snaps: &[RepoSnapshot]) -> Vec<Item> {
    let mut items = Vec::new();
    for snap in snaps.iter().filter(|s| !s.archived) {
        let repo = &snap.repo;
        for issue in snap
            .issues
            .iter()
            .filter(|i| i.state == "open" && has_label(&i.labels, NEEDS_ME_LABEL))
        {
            let mut item = Item {
                what: format!("{repo}#{}: {}", issue.number, issue.title),
                why: format!("Labelled {NEEDS_ME_LABEL}."),
                source: Source::NeedsMe {
                    repo: repo.clone(),
                    number: issue.number,
                },
                link: format!("https://github.com/{repo}/issues/{}", issue.number),
                action: "Open issue".to_string(),
                since: snap.read_at,
            };
            if has_label(&issue.labels, IT_LABEL) {
                item.why = format!("An IT ticket labelled {NEEDS_ME_LABEL}.");
                item.source = Source::ItTicket {
                    repo: repo.clone(),
                    number: issue.number,
                };
                item.action = "Open ticket".to_string();
            }
            items.push(item);
        }
        for pr in snap.pulls.iter().filter(|p| p.state == "open") {
            let what = format!("{repo}#{}: {}", pr.number, pr.title);
            let link = format!("https://github.com/{repo}/pull/{}", pr.number);
            if has_label(&pr.labels, NEEDS_ME_LABEL) {
                items.push(Item {
                    what: what.clone(),
                    why: format!("Labelled {NEEDS_ME_LABEL}."),
                    source: Source::NeedsMe {
                        repo: repo.clone(),
                        number: pr.number,
                    },
                    link: link.clone(),
                    action: "Open PR".to_string(),
                    since: snap.read_at,
                });
            }
            if pr
                .verdicts
                .last()
                .is_some_and(|v| v.verdict == "FAIL" && v.needs_me && v.sha == pr.head_sha)
            {
                items.push(Item {
                    what: what.clone(),
                    why: "The review posted a FAIL without a fix: a design question or a decision of mine."
                        .to_string(),
                    source: Source::ReviewFail {
                        repo: repo.clone(),
                        pr: pr.number,
                    },
                    link: link.clone(),
                    action: "Open PR".to_string(),
                    since: snap.read_at,
                });
            }
            if has_label(&pr.labels, AT_FABLE_LABEL) {
                items.push(Item {
                    what,
                    why: "The review ladder reached Fable.".to_string(),
                    source: Source::LadderAtFable {
                        repo: repo.clone(),
                        pr: pr.number,
                    },
                    link,
                    action: "Open PR".to_string(),
                    since: snap.read_at,
                });
            }
        }
    }
    items
}

/// WAIT-1, IT-4: the item of a PR with no PASS after its 2 reviews, closing `issue`. With
/// `bug_filed` it links to a search for the bug's title: the queue gives the number later.
pub fn ladder_out_item(repo: &str, pr: u64, issue: u64, bug_filed: bool, at: UnixSeconds) -> Item {
    let (why, link, action) = if bug_filed {
        (
            format!("No PASS after 2 reviews. A bug was filed in {repo}."),
            format!("https://github.com/{repo}/issues?q=is%3Aissue+in%3Atitle+%22PR+{pr}+has+no+PASS+after+2+reviews%22"),
            "Open bug",
        )
    } else {
        (
            format!("No PASS after 2 reviews. No bug was filed: issue #{issue} does not carry exactly one feature: label."),
            format!("https://github.com/{repo}/pull/{pr}"),
            "Open PR",
        )
    };
    Item {
        what: format!("Review {repo}#{pr}"),
        why,
        source: Source::LadderOut {
            repo: repo.to_string(),
            pr,
        },
        link,
        action: action.to_string(),
        since: at,
    }
}

/// WAIT-1, FD-8: a Claude handoff not yet opened. The ask's words are not shown: every role that
/// can read Waiting on you sees the item.
pub fn handoff_item(handoff_id: &str, at: UnixSeconds) -> Item {
    Item {
        what: "Open a Claude handoff".to_string(),
        why: "A chat was handed to Claude and is not opened yet (FD-8).".to_string(),
        source: Source::Handoff {
            handoff_id: handoff_id.to_string(),
        },
        link: format!("handoff:{handoff_id}"),
        action: "Open in Claude".to_string(),
        since: at,
    }
}

/// WAIT-1: the days a Claude handoff stays in the list unopened.
pub const HANDOFF_EXPIRY_DAYS: i64 = 7;

/// WAIT-1: true when `item` is a Claude handoff listed `HANDOFF_EXPIRY_DAYS` ago or more; no
/// other source expires.
pub fn handoff_expired(item: &Item, now: UnixSeconds) -> bool {
    matches!(item.source, Source::Handoff { .. })
        && now - item.since >= HANDOFF_EXPIRY_DAYS * 86_400
}

/// The handoff id of a handoff that has no chat thread, from its prompt: `ask-` and the prompt's
/// 64-bit FNV-1a hash as 16 hex digits, so the same ask is the same handoff.
pub fn handoff_key(prompt: &str) -> String {
    let hash = prompt
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3)
        });
    format!("ask-{hash:016x}")
}

/// What the lock on `handoffs.json` says holds it.
const HANDOFF_HOLDER: &str = "a change to the Claude handoffs";

/// The prompts of the handoffs not yet opened, by handoff id.
fn handoffs_file(data_dir: &Path) -> PathBuf {
    data_dir.join("waiting").join("handoffs.json")
}

/// WAIT-1, FD-8: add the item of the handoff whose prompt is `prompt` and keep the prompt, under
/// `handoff_key(prompt)`. A handoff that waits already keeps its item, and so the time it first
/// showed.
pub fn add_handoff(data_dir: &Path, prompt: &str, now: UnixSeconds) -> Result<(), CoreError> {
    keep_handoff(data_dir, &handoff_key(prompt), prompt, now)
}

/// WAIT-1, FD-8: `add_handoff` for a chat that moved to Claude, under the chat's own
/// `handoff_id`: a chat has one handoff. Asked again with another prompt (a new ask, or the same
/// ask after the rolling summary changed), its item and its prompt are replaced, not added to.
pub fn add_chat_handoff(
    data_dir: &Path,
    handoff_id: &str,
    prompt: &str,
    now: UnixSeconds,
) -> Result<(), CoreError> {
    keep_handoff(data_dir, handoff_id, prompt, now)
}

fn keep_handoff(
    data_dir: &Path,
    key: &str,
    prompt: &str,
    now: UnixSeconds,
) -> Result<(), CoreError> {
    let item = handoff_item(key, now);
    crate::state_file::change(
        &handoffs_file(data_dir),
        LOCAL_LOCK_WAIT,
        Some(HANDOFF_HOLDER),
        |prompts: &mut BTreeMap<String, String>| {
            let local = LocalItems::new(data_dir);
            let mut expired = false;
            for old in local.load()? {
                if let Source::Handoff { handoff_id } = &old.source {
                    if handoff_expired(&old, now) {
                        local.remove(&old.source)?;
                        prompts.remove(handoff_id);
                        expired = true;
                    }
                }
            }
            if prompts.get(key).map(String::as_str) == Some(prompt) {
                local.add_new(item)?;
                return Ok(((), expired));
            }
            local.add(item)?;
            prompts.insert(key.to_string(), prompt.to_string());
            Ok(((), true))
        },
    )
}

/// WAIT-3, FD-8: the handoff `key` is opened: take its item and its prompt out and return the
/// prompt; `None` when none is kept.
pub fn open_handoff(data_dir: &Path, key: &str) -> Result<Option<String>, CoreError> {
    let path = handoffs_file(data_dir);
    let source = Source::Handoff {
        handoff_id: key.to_string(),
    };
    let local = LocalItems::new(data_dir);
    // No prompt kept under this key: at most the item is left to take, and `handoffs.json` is
    // not written.
    let kept: BTreeMap<String, String> = crate::state_file::load(&path)?;
    if !kept.contains_key(key) {
        local.remove(&source)?;
        return Ok(None);
    }
    crate::state_file::change(
        &path,
        LOCAL_LOCK_WAIT,
        Some(HANDOFF_HOLDER),
        |prompts: &mut BTreeMap<String, String>| {
            local.remove(&source)?;
            let prompt = prompts.remove(key);
            let changed = prompt.is_some();
            Ok((prompt, changed))
        },
    )
}

/// True when two requests ask for the same thing: both an archive or both a restore, of one
/// repo. The repo's `owner/name` is compared without case, as GitHub compares it.
fn same_request(a: &GuardedAction, b: &GuardedAction) -> bool {
    match (a, b) {
        (GuardedAction::DeleteRepo { repo: a }, GuardedAction::DeleteRepo { repo: b })
        | (
            GuardedAction::RestoreOverLive { repo: a },
            GuardedAction::RestoreOverLive { repo: b },
        ) => a.eq_ignore_ascii_case(b),
        _ => false,
    }
}

/// WAIT-1, CORE-3: a guarded action asked for from the CLI or MCP; `text` is the guard's
/// `Verdict::ToWaiting` text.
pub fn guarded_item(action: &GuardedAction, text: &str, at: UnixSeconds) -> Item {
    let link = match action {
        GuardedAction::Merge { repo, pr } => format!("https://github.com/{repo}/pull/{pr}"),
        GuardedAction::DeleteRepo { repo } | GuardedAction::RestoreOverLive { repo } => {
            format!("https://github.com/{repo}")
        }
    };
    Item {
        what: text.to_string(),
        why: "Asked for from the CLI or MCP; only the app can do it, after I confirm (CORE-3)."
            .to_string(),
        source: Source::GuardedAction {
            text: text.to_string(),
        },
        link,
        action: "Confirm in the app".to_string(),
        since: at,
    }
}

/// WAIT-1, BAK-2: a refused backup; `reason` is `backup::refuse_reason`'s text, `dir` the
/// backup folder that kept the old copy.
pub fn refused_backup_item(repo: &str, reason: &str, dir: &Path, at: UnixSeconds) -> Item {
    Item {
        what: format!("Check the {repo} backup"),
        why: format!("The new backup was refused and the old one kept: {reason}"),
        source: Source::RefusedBackup {
            repo: repo.to_string(),
        },
        link: dir.display().to_string(),
        action: "Open the backup folder".to_string(),
        since: at,
    }
}

/// WAIT-1, SKY-9: the item for a stale priority copy, `None` while it is fresh.
pub fn stale_priority_item(copy: &PriorityCopy, path: &Path, now: UnixSeconds) -> Option<Item> {
    if !priority::is_stale(copy, now) {
        return None;
    }
    Some(Item {
        what: "Refresh the priority copy".to_string(),
        why: format!(
            "The priority copy is {} days old; the sky does not trust it after {STALE_DAYS} days.",
            priority::age_days(copy, now)
        ),
        source: Source::StalePriority,
        link: path.display().to_string(),
        action: "Refresh in Claude".to_string(),
        since: copy.updated_at + STALE_DAYS * 86_400,
    })
}

/// WAIT-1, SKY-9 (#344): the priority copy's item from `<data>/priority.json`: none without a
/// copy or while it is fresh; one when it is stale, or when it does not read (a copy the sky
/// cannot use is no more trusted than a stale one).
pub fn priority_items(data_dir: &Path, now: UnixSeconds) -> Vec<Item> {
    let path = data_dir.join(PRIORITY_FILE);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Vec::new(),
        Err(e) => return vec![unreadable_priority_item(&path, &e.to_string(), now)],
    };
    match priority::parse(&text) {
        Ok(copy) => stale_priority_item(&copy, &path, now).into_iter().collect(),
        Err(e) => vec![unreadable_priority_item(&path, &e.to_string(), now)],
    }
}

fn unreadable_priority_item(path: &Path, why: &str, now: UnixSeconds) -> Item {
    Item {
        what: "Refresh the priority copy".to_string(),
        why: format!("The priority copy does not read ({why}); the sky cannot use it."),
        source: Source::StalePriority,
        link: path.display().to_string(),
        action: "Refresh in Claude".to_string(),
        since: now,
    }
}

/// WAIT-1: one item per open owner step of a runner (`RunnerItems::list`). A file that does not
/// read gives one item saying so, as the priority copy does.
pub fn runner_items(data_dir: &Path) -> Vec<Item> {
    runner_items_at(data_dir, SystemClock.now())
}

/// `runner_items`, with `now` as the time of the item for a file that does not read.
pub(crate) fn runner_items_at(data_dir: &Path, now: UnixSeconds) -> Vec<Item> {
    let store = RunnerItems::new(data_dir);
    let link = store.path().display().to_string();
    match store.list() {
        Ok(open) => open
            .into_iter()
            .map(|step| runner_item(step, link.clone()))
            .collect(),
        Err(e) => vec![Item {
            what: "Check the runner items".to_string(),
            why: format!("The runner items do not read ({e}); an owner step may wait in them."),
            source: Source::RunnerStep { id: String::new() },
            link,
            action: "Open the runner item".to_string(),
            since: now,
        }],
    }
}

fn runner_item(step: WaitingItem, link: String) -> Item {
    Item {
        what: format!("{}: {}", step.unit, step.needs),
        why: format!(
            "{} Choices: {}; recommended {}.",
            step.why,
            step.choices.join(", "),
            step.recommended
        ),
        source: Source::RunnerStep { id: step.id },
        link,
        action: "Open the runner item".to_string(),
        since: step.opened,
    }
}

/// WAIT-1: the items no snapshot holds, kept in `<data>/waiting/local.json`.
pub struct LocalItems {
    path: PathBuf,
    /// How long a change waits for another's lock: `LOCAL_LOCK_WAIT`. Only a test that runs many
    /// changes at once on a loaded machine sets more (#442).
    wait: std::time::Duration,
}

impl LocalItems {
    pub fn new(data_dir: &Path) -> Self {
        Self {
            path: data_dir.join("waiting").join("local.json"),
            wait: LOCAL_LOCK_WAIT,
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// No file is no items; a file that does not parse is a `CoreError::Parse` naming it.
    pub fn load(&self) -> Result<Vec<Item>, CoreError> {
        crate::state_file::load(&self.path)
    }

    /// Replace the item with the same `source` in place, or push it at the end.
    pub fn add(&self, item: Item) -> Result<(), CoreError> {
        self.change(|items| {
            match items.iter().position(|old| old.source == item.source) {
                Some(i) => items[i] = item,
                None => items.push(item),
            }
            true
        })
        .map(|_| ())
    }

    /// Push `item` unless one is there already for its `source`, or for the archive or restore
    /// it asks for, whichever face filed that one (#347); the one there is kept as it is. A
    /// request asked for again must not reset a held restore's item, nor sit beside it as a
    /// plain one: the next confirm of either would run the whole restore again. True when it
    /// was added.
    pub fn add_new(&self, item: Item) -> Result<bool, CoreError> {
        let asks = crate::confirm::guarded_request(&item);
        let there = |old: &Item| {
            old.source == item.source
                || asks.as_ref().is_some_and(|new| {
                    crate::confirm::guarded_request(old)
                        .is_some_and(|held| same_request(&held, new))
                })
        };
        self.change(|items| {
            if items.iter().any(there) {
                return false;
            }
            items.push(item.clone());
            true
        })
    }

    /// True when an item was removed; nothing removed writes nothing.
    pub fn remove(&self, source: &Source) -> Result<bool, CoreError> {
        // Not there now: nothing to take, no lock, no folder made. A remove that finds it is
        // ordered before any add that follows.
        if !self.load()?.iter().any(|item| item.source == *source) {
            return Ok(false);
        }
        self.change(|items| {
            let before = items.len();
            items.retain(|item| item.source != *source);
            items.len() != before
        })
    }

    /// Change the items under the file's lock (#431): read them, let `change` change them, and
    /// write them back when it says it changed something (its answer, which this returns). Every
    /// writer of `local.json` goes through here, in every face, so a writer that read the file
    /// before another's write never writes over that write: it waits, then reads it.
    pub fn change(&self, change: impl FnOnce(&mut Vec<Item>) -> bool) -> Result<bool, CoreError> {
        crate::state_file::change(&self.path, self.wait, Some(LOCAL_HOLDER), |items| {
            let changed = change(items);
            Ok((changed, changed))
        })
    }
}

/// How long a change to `local.json` waits for another's (#431): each is one read and one
/// write.
pub const LOCAL_LOCK_WAIT: std::time::Duration = std::time::Duration::from_secs(10);

/// What the lock on `local.json` says holds it.
const LOCAL_HOLDER: &str = "a change to Waiting on you";

/// #426: an archive request filed before the wording changed says `... to delete <owner/name>`;
/// it is shown as `... to archive <owner/name>`. Only the shown `what` changes: the request's
/// source text, which the confirm finds it by, stays as it was filed.
fn shown(mut item: Item) -> Item {
    if matches!(item.source, Source::GuardedAction { .. }) {
        if let Some((head, repo)) = item.what.rsplit_once(" to delete ") {
            if !repo.is_empty() && !repo.contains(' ') {
                item.what = format!("{head} to archive {repo}");
            }
        }
    }
    item
}

/// WAIT-1: merge every source's items into one list, newest first; ties by `what`. An old
/// `to delete` request is shown as `to archive` (#426).
pub fn merge(lists: Vec<Vec<Item>>) -> Vec<Item> {
    let mut items: Vec<Item> = lists.into_iter().flatten().map(shown).collect();
    items.sort_by(|a, b| b.since.cmp(&a.since).then_with(|| a.what.cmp(&b.what)));
    items
}

/// WAIT-3: the items of `next` only: an item in `previous` whose source is not in `next` is
/// dropped; one still there keeps its `since` from `previous`. An item is the same one when its
/// source and its link are (`same_source`).
pub fn carry(previous: &[Item], next: Vec<Item>) -> Vec<Item> {
    next.into_iter()
        .map(|mut item| {
            if let Some(old) = previous
                .iter()
                .find(|old| same_source(&old.source, &item.source) && old.link == item.link)
            {
                item.since = old.since;
            }
            item
        })
        .collect()
}

/// WAIT-3 (#584): whether `old` and `new` name one source. An IT ticket written before its
/// source held the repo (`repo` empty) is the same source as the ticket with that number in any
/// repo; the next record writes it back with its repo.
fn same_source(old: &Source, new: &Source) -> bool {
    match (old, new) {
        (
            Source::ItTicket {
                repo: old_repo,
                number: old_number,
            },
            Source::ItTicket {
                repo: new_repo,
                number: new_number,
            },
        ) => (old_repo.is_empty() || old_repo == new_repo) && old_number == new_number,
        _ => old == new,
    }
}

/// WAIT-1: one item per open CalDAV task, `since` = `at`.
pub fn caldav_items(tasks: &[(String, String)], at: UnixSeconds) -> Vec<Item> {
    tasks
        .iter()
        .map(|(uid, summary)| Item {
            what: summary.clone(),
            why: "A task of mine in CalDAV (U7).".to_string(),
            source: Source::CalDavTask { uid: uid.clone() },
            link: format!("caldav:{uid}"),
            action: "Mark done".to_string(),
            since: at,
        })
        .collect()
}

/// WAIT-1: ask `caldav` for its open tasks; its error is returned as it is.
pub fn from_caldav(caldav: &dyn CalDav, at: UnixSeconds) -> Result<Vec<Item>, CoreError> {
    Ok(caldav_items(&caldav.open_tasks()?, at))
}

/// WAIT-2: mark the CalDAV task behind `item` done; Err(CoreError::Parse(..)) for an item that is not a CalDAV task.
pub fn tick_caldav(caldav: &dyn CalDav, item: &Item) -> Result<Source, CoreError> {
    match &item.source {
        Source::CalDavTask { uid } => {
            caldav.mark_done(uid)?;
            Ok(item.source.clone())
        }
        other => Err(CoreError::Parse(format!(
            "only a CalDAV task can be ticked done, not {other:?}"
        ))),
    }
}

/// WAIT-3: the file of the times items first showed at, `<data>/waiting/seen.json`.
fn seen_file(data_dir: &Path) -> PathBuf {
    data_dir.join("waiting").join("seen.json")
}

/// How long a record of the seen times waits for another's lock: as `LOCAL_LOCK_WAIT`.
pub const SEEN_LOCK_WAIT: Duration = Duration::from_secs(10);

/// What the lock on `seen.json` says holds it.
const SEEN_HOLDER: &str = "a record of when items were first seen";

/// WAIT-3: record the items the stored snapshots give now, keeping the `since` each already has
/// in `seen.json` (`carry`); an item no snapshot gives any more is dropped from the file. Under
/// the file's lock: read the snapshots, carry, write when it changed. A snapshot that does not
/// read gives no items. A file that does not parse counts as empty, so it is written anew: it holds
/// nothing but these times, and left as it is no later read could record one. That is why this
/// is not `state_file::change`, which refuses such a file.
pub fn record_seen(data_dir: &Path) -> Result<(), CoreError> {
    let path = seen_file(data_dir);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)
            .map_err(|e| CoreError::Io(format!("{}: {e}", dir.display())))?;
    }
    let _held = FileLock::take_for(&path, SEEN_LOCK_WAIT, SEEN_HOLDER)?;
    let (snaps, _unreadable) = SnapshotStore::new(data_dir).load_each()?;
    let previous: Vec<Item> = match crate::state_file::load(&path) {
        Err(CoreError::Parse(_)) => Vec::new(),
        read => read?,
    };
    let next = carry(&previous, from_snapshots(&snaps));
    if next != previous {
        crate::state_file::save(&path, &next)?;
    }
    Ok(())
}

/// WAIT-3: `items` with the `since` each has in `seen.json` (`record_seen`). Read only: a missing
/// or unreadable file changes nothing.
pub fn carry_seen(data_dir: &Path, items: Vec<Item>) -> Vec<Item> {
    match crate::state_file::load::<Vec<Item>>(&seen_file(data_dir)) {
        Ok(seen) => carry(&seen, items),
        Err(_) => items,
    }
}

/// WAIT-1, WAIT-2: my CalDAV tasks (U7: waits for the address and my yes for a credential).
pub trait CalDav: Send + Sync {
    fn open_tasks(&self) -> Result<Vec<(String, String)>, CoreError>;
    fn mark_done(&self, uid: &str) -> Result<(), CoreError>;
}

/// WAIT-W: the one list the Waiting view shows: the snapshot's items and the local ones,
/// merged newest first.
pub fn assemble(snaps: &[RepoSnapshot], local: &[Item]) -> Vec<Item> {
    merge(vec![from_snapshots(snaps), local.to_vec()])
}

/// GH-1: the age in whole minutes at `now` of the oldest stored snapshot that reads, `None` with
/// no snapshot. Each view shows it beside its Refresh button. A snapshot that does not read is
/// left out, as `SnapshotStore::load_each` leaves it out.
pub fn snapshot_age_minutes(data_dir: &Path, now: UnixSeconds) -> Result<Option<i64>, CoreError> {
    let (snaps, _unreadable) = SnapshotStore::new(data_dir).load_each()?;
    Ok(oldest_age_minutes(&snaps, now))
}

/// GH-1: `snapshot_age_minutes` over snapshots already read.
pub fn oldest_age_minutes(snaps: &[RepoSnapshot], now: UnixSeconds) -> Option<i64> {
    snaps.iter().map(|snap| age_minutes(snap, now)).max()
}

/// WAIT-W: `load_at` now.
pub fn load(data_dir: &Path) -> Result<Vec<Item>, CoreError> {
    load_at(data_dir, SystemClock.now())
}

/// WAIT-W: `assemble` over the snapshot store and the local items in the app data folder, with
/// the priority copy's item at `now` (`priority_items`, #344) and the runner's open steps
/// (`runner_items`). The snapshot's items keep the `since` `seen.json` gives them (`carry_seen`).
pub fn load_at(data_dir: &Path, now: UnixSeconds) -> Result<Vec<Item>, CoreError> {
    let snaps = SnapshotStore::new(data_dir).load_all()?;
    let mut local = LocalItems::new(data_dir).load()?;
    local.retain(|item| !handoff_expired(item, now));
    Ok(merge(vec![
        carry_seen(data_dir, from_snapshots(&snaps)),
        local,
        priority_items(data_dir, now),
        runner_items_at(data_dir, now),
    ]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Barrier};

    fn data_dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("sb-431-{tag}-{}", crate::lock::run_tag()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn item(text: &str, why: &str) -> Item {
        Item {
            what: text.to_string(),
            why: why.to_string(),
            source: Source::GuardedAction {
                text: text.to_string(),
            },
            link: String::new(),
            action: "Confirm in the app".to_string(),
            since: 1,
        }
    }

    /// Files in `dir` other than `keep`: temp or lock files left behind.
    fn left_over(dir: &Path, keep: &[&str]) -> Vec<String> {
        std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|n| !keep.contains(&n.as_str()))
            .collect()
    }

    const WRITERS: usize = 4;
    const ROUNDS: usize = 40;

    /// The issue's case: one writer keeps changing one item (a confirm turning a restore request
    /// into a held one, step by step) while others add and drop their own. Every add is kept,
    /// every drop stays dropped, and the changed item ends as its last change left it.
    ///
    /// #442: about 240 changes run one behind another under the lock. On a machine loaded far
    /// past its cores the queue outlasted the 10 s `LOCAL_LOCK_WAIT`, so the last writers got the
    /// lock-busy error for a live holder, this process. This test is about lost and returned
    /// items, so each store here waits as long as it needs (as the held-restores test does, #441).
    #[test]
    fn waiting_items_written_at_once_lose_nothing_and_bring_nothing_back() {
        let wait = std::time::Duration::from_secs(5 * 60);
        let data = data_dir("local");
        LocalItems::new(&data)
            .add(item("Restore owner/demo", "step 0"))
            .unwrap();
        let start = Arc::new(Barrier::new(WRITERS + 1));
        let mut running = Vec::new();
        for writer in 0..WRITERS {
            let (data, go) = (data.clone(), start.clone());
            running.push(std::thread::spawn(move || {
                let local = LocalItems {
                    wait,
                    ..LocalItems::new(&data)
                };
                go.wait();
                for n in 0..ROUNDS {
                    let mine = format!("w{writer}-{n}");
                    assert!(local
                        .add_new(item(&mine, "kept"))
                        .unwrap_or_else(|e| panic!("add {mine}: {e}")));
                    if n % 2 == 1 {
                        let gone = Source::GuardedAction { text: mine.clone() };
                        assert!(local
                            .remove(&gone)
                            .unwrap_or_else(|e| panic!("remove {mine}: {e}")));
                    }
                }
            }));
        }
        {
            let (data, go) = (data.clone(), start.clone());
            running.push(std::thread::spawn(move || {
                let local = LocalItems {
                    wait,
                    ..LocalItems::new(&data)
                };
                go.wait();
                for n in 1..=ROUNDS {
                    local
                        .add(item("Restore owner/demo", &format!("step {n}")))
                        .unwrap_or_else(|e| panic!("step {n}: {e}"));
                }
            }));
        }
        for thread in running {
            thread.join().unwrap();
        }
        let items = LocalItems::new(&data).load().unwrap();
        let mut lost = Vec::new();
        let mut back = Vec::new();
        for writer in 0..WRITERS {
            for n in 0..ROUNDS {
                let mine = format!("w{writer}-{n}");
                let there = items.iter().any(|i| i.what == mine);
                if n % 2 == 0 && !there {
                    lost.push(mine);
                } else if n % 2 == 1 && there {
                    back.push(mine);
                }
            }
        }
        assert!(lost.is_empty(), "{} added items lost: {lost:?}", lost.len());
        assert!(
            back.is_empty(),
            "{} dropped items came back: {back:?}",
            back.len()
        );
        let restore: Vec<&Item> = items
            .iter()
            .filter(|i| i.what == "Restore owner/demo")
            .collect();
        assert_eq!(restore.len(), 1);
        assert_eq!(
            restore[0].why,
            format!("step {ROUNDS}"),
            "an older copy of the item was put back"
        );
        assert_eq!(items.len(), 1 + WRITERS * ROUNDS / 2);
        assert_eq!(
            left_over(&data.join("waiting"), &["local.json"]),
            Vec::<String>::new()
        );
    }
}
