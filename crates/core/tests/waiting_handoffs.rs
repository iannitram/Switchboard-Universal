//! WAIT-1 (#570): Claude handoffs not yet opened and IT tickets that need me are Waiting on you
//! items.

use std::path::{Path, PathBuf};

use serde_json::{json, Value};
use switchboard_core::fleet::FleetBridge;
use switchboard_core::frontdoor::adapters::ChatTransport;
use switchboard_core::frontdoor::answer::{answer_route, AnswerContext, ChatReply};
use switchboard_core::frontdoor::ask::{ask_on, Seams};
use switchboard_core::frontdoor::chat::{ChatPick, ChatRoute};
use switchboard_core::github::{Issue, RepoSnapshot};
use switchboard_core::read::waiting::load;
use switchboard_core::waiting::{
    add_chat_handoff, add_handoff, carry, from_snapshots, handoff_key, open_handoff, Item,
    LocalItems, Source,
};
use switchboard_core::CoreError;

const NOW: i64 = 1_794_121_200;

fn data_dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sb-570-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn handoffs(data: &Path) -> Vec<Item> {
    LocalItems::new(data)
        .load()
        .unwrap()
        .into_iter()
        .filter(|i| matches!(i.source, Source::Handoff { .. }))
        .collect()
}

// --- IT tickets ---

fn issue(number: u64, labels: &[&str]) -> Issue {
    Issue {
        number,
        title: format!("Ticket {number}"),
        state: "open".to_string(),
        labels: labels.iter().map(|l| l.to_string()).collect(),
        ..Issue::default()
    }
}

#[test]
fn an_it_ticket_that_needs_me_is_one_it_item() {
    let snap = RepoSnapshot {
        repo: "owner/pipeline".to_string(),
        read_at: NOW,
        issues: vec![
            issue(1, &["it", "needs-ian"]),
            issue(2, &["it"]),
            issue(3, &["needs-ian"]),
        ],
        ..RepoSnapshot::default()
    };
    let items = from_snapshots(&[snap]);
    let sources: Vec<&Source> = items.iter().map(|i| &i.source).collect();
    assert_eq!(
        sources,
        [
            &Source::ItTicket {
                repo: "owner/pipeline".to_string(),
                number: 1
            },
            &Source::NeedsMe {
                repo: "owner/pipeline".to_string(),
                number: 3
            }
        ]
    );
    assert_eq!(items[0].what, "owner/pipeline#1: Ticket 1");
    assert_eq!(items[0].action, "Open ticket");
    assert_eq!(items[0].link, "https://github.com/owner/pipeline/issues/1");
    assert_eq!(items[0].since, NOW);
    assert_eq!(items[1].action, "Open issue");
}

/// An IT ticket's source names its repo: two repos' tickets with one number are two items,
/// each with the time it first showed.
#[test]
fn it_tickets_with_one_number_in_two_repos_keep_their_own_times() {
    let snap = |repo: &str, read_at: i64| RepoSnapshot {
        repo: repo.to_string(),
        read_at,
        issues: vec![issue(1, &["it", "needs-ian"])],
        ..RepoSnapshot::default()
    };
    let seen = from_snapshots(&[snap("owner/a", 100), snap("owner/b", 200)]);
    let next = from_snapshots(&[snap("owner/b", NOW), snap("owner/a", NOW)]);
    assert_ne!(next[0].source, next[1].source);
    let carried = carry(&seen, next);
    let times: Vec<(&str, i64)> = carried.iter().map(|i| (i.what.as_str(), i.since)).collect();
    assert_eq!(
        times,
        [("owner/b#1: Ticket 1", 200), ("owner/a#1: Ticket 1", 100)]
    );
}

// --- the handoff store ---

#[test]
fn a_key_is_the_prompts_stable_hash() {
    // FNV-1a 64 of "a".
    assert_eq!(handoff_key("a"), "ask-af63dc4c8601ec8c");
    assert_ne!(handoff_key("a"), handoff_key("b"));
}

#[test]
fn an_added_handoff_is_one_item_and_opens_once() {
    let data = data_dir("open");
    let long = format!("\n  {}\nsecond line", "x".repeat(150));
    add_handoff(&data, &long, NOW).unwrap();
    add_handoff(&data, &long, NOW + 60).unwrap();

    let items = load(&data, NOW + 60).unwrap().items;
    assert_eq!(items.len(), 1);
    let key = handoff_key(&long);
    assert_eq!(
        items[0].source,
        Source::Handoff {
            handoff_id: key.clone()
        }
    );
    assert_eq!(items[0].what, "Open a Claude handoff");
    assert!(!items[0].what.contains('x') && !items[0].what.contains("second line"));
    assert_eq!(items[0].action, "Open in Claude");
    // The item keeps the time it first showed.
    assert_eq!(items[0].since, NOW);

    assert_eq!(open_handoff(&data, &key).unwrap(), Some(long));
    assert!(handoffs(&data).is_empty());
    assert_eq!(open_handoff(&data, &key).unwrap(), None);
}

#[test]
fn a_packet_prompts_item_names_the_ask() {
    let data = data_dir("packet");
    let prompt = "Summary\nMonads.\n\nLast turns\nuser: why\n\nLinks\n\n\nAsk\nrefactor it\nnow";
    add_handoff(&data, prompt, NOW).unwrap();
    let what = &handoffs(&data)[0].what;
    assert_eq!(what, "Open a Claude handoff");
    assert!(!what.contains("refactor") && !what.contains("now"));
    assert_eq!(
        open_handoff(&data, &handoff_key(prompt))
            .unwrap()
            .as_deref(),
        Some(prompt)
    );
}

#[test]
fn opening_an_unknown_key_writes_nothing() {
    let data = data_dir("unknown");
    assert_eq!(open_handoff(&data, "ask-nope").unwrap(), None);
    assert!(!data.join("waiting/local.json").exists());
    assert!(!data.join("waiting/handoffs.json").exists());
}

// --- answer ---

struct Fake;

impl ChatTransport for Fake {
    fn post_json(&self, _url: &str, _body: &Value) -> Result<Value, CoreError> {
        Ok(json!({
            "choices": [{"message": {"content": "A monad is a monoid."}}],
            "usage": {"prompt_tokens": 10, "completion_tokens": 4}
        }))
    }

    fn post_json_headers(
        &self,
        url: &str,
        _headers: &[(String, String)],
        body: &Value,
    ) -> Result<Value, CoreError> {
        self.post_json(url, body)
    }
}

fn answer(data: &Path, pick: ChatPick, message: &str, thread: Option<&str>) -> ChatReply {
    let env = |_: &str| None;
    let transport = || -> Box<dyn ChatTransport> { Box::new(Fake) };
    let ctx = AnswerContext {
        data_dir: data,
        qwen_base_url: Some("http://127.0.0.1:8080"),
        qwen_model: None,
        env: &env,
        transport: &transport,
        may_spend: &|_| true,
    };
    let route = ChatRoute {
        step: "rules".to_string(),
        kind: None,
        pick,
    };
    answer_route(route, message, thread, &ctx).unwrap()
}

fn claude() -> ChatPick {
    ChatPick::ClaudeHandoff {
        reason: "needs tools".to_string(),
        model: None,
    }
}

#[test]
fn a_new_thread_handoff_adds_one_item_for_the_message() {
    let data = data_dir("new");
    let reply = answer(&data, claude(), "plan the rewrite", None);
    assert_eq!(reply.handoff_id, None);
    answer(&data, claude(), "plan the rewrite", None);
    let items = handoffs(&data);
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].what, "Open a Claude handoff");
    assert_eq!(
        open_handoff(&data, &handoff_key("plan the rewrite"))
            .unwrap()
            .as_deref(),
        Some("plan the rewrite")
    );
}

#[test]
fn a_moved_chats_handoff_adds_one_item_for_the_packet() {
    let data = data_dir("moved");
    let qwen = ChatPick::Service {
        service: "qwen".to_string(),
        model: "qwen-small".to_string(),
    };
    answer(&data, qwen, "what is a monad", Some("t-1"));
    assert!(handoffs(&data).is_empty());

    let packet = answer(&data, claude(), "refactor it", Some("t-1"))
        .packet
        .unwrap();
    answer(&data, claude(), "refactor it", Some("t-1"));

    let items = handoffs(&data);
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].what, "Open a Claude handoff");
    assert!(!items[0].what.contains("refactor"));
    // The chat's handoff is kept under the chat's own id, not under the prompt's key.
    assert_eq!(
        items[0].source,
        Source::Handoff {
            handoff_id: "t-1".to_string()
        }
    );
    assert_eq!(open_handoff(&data, &handoff_key(&packet)).unwrap(), None);
    assert_eq!(handoffs(&data).len(), 1);
    assert_eq!(open_handoff(&data, "t-1").unwrap(), Some(packet));
    assert!(handoffs(&data).is_empty());
}

/// A chat has one handoff: asked again with another prompt (another ask, or the same ask after
/// the rolling summary changed), the item and the prompt are replaced.
#[test]
fn a_chats_later_handoff_replaces_its_earlier_one() {
    let data = data_dir("replace");
    add_chat_handoff(&data, "t-1", "Summary\nOld.\n\nAsk\nrefactor it", NOW).unwrap();
    add_chat_handoff(&data, "t-2", "Summary\nOther.\n\nAsk\nship it", NOW).unwrap();
    let later = "Summary\nNew.\n\nAsk\nrefactor it again";
    add_chat_handoff(&data, "t-1", later, NOW + 60).unwrap();

    let items = handoffs(&data);
    let shown: Vec<(&str, &str, i64)> = items
        .iter()
        .map(|i| (i.what.as_str(), i.link.as_str(), i.since))
        .collect();
    assert_eq!(
        shown,
        [
            ("Open a Claude handoff", "handoff:t-1", NOW + 60),
            ("Open a Claude handoff", "handoff:t-2", NOW)
        ]
    );
    assert_eq!(open_handoff(&data, "t-1").unwrap().as_deref(), Some(later));
    assert_eq!(handoffs(&data).len(), 1);
}

/// FD-8: a handoff that cannot be added to Waiting on you is still handed off; the ask does not
/// fail, and a moved chat's reply still carries its packet.
#[test]
fn a_waiting_list_that_does_not_read_does_not_fail_the_handoff() {
    let data = data_dir("unlisted");
    let qwen = ChatPick::Service {
        service: "qwen".to_string(),
        model: "qwen-small".to_string(),
    };
    answer(&data, qwen, "what is a monad", Some("t-1"));
    let local = data.join("waiting/local.json");
    std::fs::create_dir_all(local.parent().unwrap()).unwrap();
    std::fs::write(&local, "[1, 2").unwrap();

    let new = answer(&data, claude(), "plan the rewrite", None);
    assert!(matches!(new.route.pick, ChatPick::ClaudeHandoff { .. }));
    let moved = answer(&data, claude(), "refactor it", Some("t-1"));
    assert!(moved
        .packet
        .is_some_and(|p| p.ends_with("\n\nAsk\nrefactor it")));
    assert_eq!(std::fs::read_to_string(&local).unwrap(), "[1, 2");
    assert!(!data.join("waiting/handoffs.json").exists());
}

// --- dry run ---

#[test]
fn a_dry_run_adds_no_item() {
    let dir = data_dir("dry");
    let stub = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fleet-stub");
    let root = dir.join("pipeline");
    for sub in ["tools/fleet", "answers"] {
        std::fs::create_dir_all(root.join(sub)).unwrap();
    }
    for file in [
        "tools/fleet/fleet.py",
        "answers/actions.json",
        "answers/budget.json",
    ] {
        std::fs::copy(stub.join(file), root.join(file)).unwrap();
    }
    let env = |_: &str| None;
    let transport = || -> Box<dyn ChatTransport> { Box::new(Fake) };
    let seams = Seams {
        machine: None,
        small: None,
        env: &env,
        transport: &transport,
        qwen_up: &|_| false,
    };
    let data = dir.join("data");
    let asked = ask_on(
        &FleetBridge::with_root(&root),
        &data,
        "ask Claude to refactor it",
        None,
        true,
        &seams,
    )
    .unwrap();
    assert!(
        matches!(asked.reply.route.pick, ChatPick::ClaudeHandoff { .. }),
        "{:?}",
        asked.reply.route.pick
    );
    assert!(!data.exists());
}
