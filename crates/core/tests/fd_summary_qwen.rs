//! FD-6: when the outgoing model's pool may not spend, local Qwen writes the rolling summary of a
//! move. The fleet is a stub; the chat transport is a fake. No service is called.

use serde_json::{json, Value};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use switchboard_core::fleet::FleetBridge;
use switchboard_core::frontdoor::adapters::ChatTransport;
use switchboard_core::frontdoor::answer::{answer_route, qwen_model, AnswerContext, ChatReply};
use switchboard_core::frontdoor::ask::{ask_on, Seams};
use switchboard_core::frontdoor::chat::{ChatPick, ChatRoute};
use switchboard_core::frontdoor::thread::ThreadStore;
use switchboard_core::joblog::JobRow;
use switchboard_core::CoreError;

/// The local Qwen server of every chat here, and the model name it is asked for.
const QWEN_URL: &str = "http://127.0.0.1:8080";
const QWEN_MODEL: &str = "qwen-test";

const FLEET: &str = r#"import os, sys
if os.environ.get("STUB_CALLS"):
    with open(os.environ["STUB_CALLS"], "a", encoding="utf-8") as f:
        f.write(" ".join(sys.argv[1:]) + "\n")
if sys.argv[1:2] == ["actions"]:
    sys.stdout.write("{}")
    sys.exit(0)
if sys.argv[1:3] == ["budget", "allow"]:
    braked = os.environ.get("STUB_BRAKED", "").split(",")
    if "broken" in braked:
        sys.exit(3)
    sys.exit(75 if sys.argv[3] in braked else 0)
if sys.argv[1:2] == ["attach"]:
    sys.stdin.read()
    sys.exit(0)
sys.exit(2)
"#;

fn root(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sb-summary-qwen-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("tools").join("fleet")).unwrap();
    std::fs::write(d.join("tools").join("fleet").join("fleet.py"), FLEET).unwrap();
    d
}

// --- the fake chat services ---

type Seen = Arc<Mutex<Vec<(String, Value)>>>;

/// Answers every call with the next of `replies` (the last one again when they run out). With
/// `down`, the local Qwen server cannot be reached.
struct Fake {
    seen: Seen,
    replies: Arc<Mutex<Vec<String>>>,
    down: bool,
}

impl ChatTransport for Fake {
    fn post_json(&self, url: &str, body: &Value) -> Result<Value, CoreError> {
        self.seen
            .lock()
            .unwrap()
            .push((url.to_string(), body.clone()));
        if self.down && url.starts_with(QWEN_URL) {
            return Err(CoreError::Refused("connection refused".to_string()));
        }
        let mut replies = self.replies.lock().unwrap();
        let text = if replies.len() > 1 {
            replies.remove(0)
        } else {
            replies[0].clone()
        };
        Ok(json!({
            "choices": [{"message": {"content": text}}],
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

struct Chat {
    data: PathBuf,
    seen: Seen,
    replies: Arc<Mutex<Vec<String>>>,
    qwen_url: Option<&'static str>,
    qwen_model: Option<&'static str>,
    /// The local Qwen server cannot be reached.
    down: bool,
    /// The services `may_spend` answers false for.
    braked: Vec<&'static str>,
    /// Every service `may_spend` was asked about, in order.
    gated: RefCell<Vec<String>>,
}

impl Chat {
    fn new(data: &Path) -> Self {
        Chat {
            data: data.to_path_buf(),
            seen: Seen::default(),
            replies: Arc::new(Mutex::new(vec!["ok".to_string()])),
            qwen_url: Some(QWEN_URL),
            qwen_model: Some(QWEN_MODEL),
            down: false,
            braked: Vec::new(),
            gated: RefCell::default(),
        }
    }

    fn replies(&self, replies: &[&str]) {
        *self.replies.lock().unwrap() = replies.iter().map(|r| r.to_string()).collect();
    }

    fn send(&self, route: ChatRoute, message: &str) -> ChatReply {
        let env = |name: &str| (name == "DEEPSEEK_API_KEY").then(|| "test-key".to_string());
        let (seen, replies, down) = (self.seen.clone(), self.replies.clone(), self.down);
        let transport = move || -> Box<dyn ChatTransport> {
            Box::new(Fake {
                seen: seen.clone(),
                replies: replies.clone(),
                down,
            })
        };
        let may_spend = |service: &str| {
            self.gated.borrow_mut().push(service.to_string());
            !self.braked.contains(&service)
        };
        let ctx = AnswerContext {
            data_dir: &self.data,
            qwen_base_url: self.qwen_url,
            qwen_model: self.qwen_model,
            env: &env,
            transport: &transport,
            may_spend: &may_spend,
        };
        answer_route(route, message, Some("t"), &ctx).unwrap()
    }

    fn calls(&self) -> Vec<(String, Value)> {
        self.seen.lock().unwrap().clone()
    }
}

fn to(service: &str, model: &str) -> ChatRoute {
    ChatRoute {
        step: "labeller".to_string(),
        kind: Some("quick-lookup".to_string()),
        pick: ChatPick::Service {
            service: service.to_string(),
            model: model.to_string(),
        },
    }
}

fn deepseek() -> ChatRoute {
    to("deepseek", "deepseek-chat")
}

fn ask_claude() -> ChatRoute {
    ChatRoute {
        step: "explicit ask claude".to_string(),
        kind: None,
        pick: ChatPick::ClaudeHandoff {
            reason: "ask claude".to_string(),
            model: None,
        },
    }
}

/// A thread `t` that `route`'s model answered once: "what is a monad". Nothing asked since is
/// counted.
fn opened(chat: &Chat, route: ChatRoute) {
    chat.replies(&["A monad is a monoid."]);
    chat.send(route, "what is a monad");
    chat.seen.lock().unwrap().clear();
}

fn summary_row(data: &Path) -> JobRow {
    ThreadStore::new(data)
        .read("t")
        .unwrap()
        .into_iter()
        .find(|r| r.role.as_deref() == Some("summary"))
        .unwrap()
}

#[test]
fn local_qwen_writes_the_summary_when_the_outgoing_pool_may_not_spend() {
    let data = root("writes").join("data");
    let mut chat = Chat::new(&data);
    opened(&chat, deepseek());
    chat.braked = vec!["deepseek"];
    chat.replies(&["We talked about monads."]);
    let reply = chat.send(ask_claude(), "ask Claude to refactor it");

    let calls = chat.calls();
    assert_eq!(calls.len(), 1, "the summary alone: {calls:?}");
    assert!(calls[0].0.starts_with(QWEN_URL), "{}", calls[0].0);
    assert_eq!(calls[0].1["model"], QWEN_MODEL);
    assert!(reply
        .packet
        .unwrap()
        .starts_with("Summary\nWe talked about monads."));
    assert_eq!(*chat.gated.borrow(), ["deepseek", "qwen"]);
    let row = summary_row(&data);
    assert_eq!(row.text.as_deref(), Some("We talked about monads."));
    assert_eq!(row.covers_turns, Some(2));
    assert_eq!(row.tokens_in, Some(10));
    assert_eq!(row.tokens_out, Some(4));
}

#[test]
fn with_no_qwen_to_ask_the_earlier_summary_is_carried() {
    for (name, url, model, braked, gated) in [
        ("no-model", Some(QWEN_URL), None, "", &["deepseek"][..]),
        ("no-url", None, Some(QWEN_MODEL), "", &["deepseek"][..]),
        (
            "qwen-braked",
            Some(QWEN_URL),
            Some(QWEN_MODEL),
            "qwen",
            &["deepseek", "qwen"][..],
        ),
    ] {
        let data = root(name).join("data");
        let mut chat = Chat::new(&data);
        opened(&chat, deepseek());
        chat.qwen_url = url;
        chat.qwen_model = model;
        chat.braked = vec!["deepseek", braked];
        let reply = chat.send(ask_claude(), "ask Claude to refactor it");

        assert!(chat.calls().is_empty(), "{name}: {:?}", chat.calls());
        assert!(
            reply.packet.unwrap().starts_with("Summary\n\n"),
            "{name}: it had none"
        );
        assert_eq!(*chat.gated.borrow(), gated, "{name}");
        assert_eq!(summary_row(&data).covers_turns, None, "{name}");
    }
}

#[test]
fn a_qwen_that_cannot_be_reached_leaves_the_stored_summary() {
    let data = root("down").join("data");
    let mut chat = Chat::new(&data);
    opened(&chat, deepseek());
    chat.replies(&["We talked about monads."]);
    chat.send(ask_claude(), "ask Claude to refactor it");
    chat.replies(&["A functor maps."]);
    chat.send(deepseek(), "and a functor");
    let stored = summary_row(&data);
    chat.seen.lock().unwrap().clear();

    chat.braked = vec!["deepseek"];
    chat.down = true;
    let reply = chat.send(ask_claude(), "ask Claude about both");
    assert_eq!(chat.calls().len(), 1, "Qwen was tried");
    assert!(reply
        .packet
        .unwrap()
        .starts_with("Summary\nWe talked about monads."));
    assert_eq!(summary_row(&data).text, stored.text);
    assert_eq!(summary_row(&data).covers_turns, stored.covers_turns);
}

#[test]
fn a_pool_that_may_spend_writes_its_own_summary_and_qwen_is_not_asked_about() {
    let data = root("may-spend").join("data");
    let chat = Chat::new(&data);
    opened(&chat, deepseek());
    chat.send(ask_claude(), "ask Claude to refactor it");

    let calls = chat.calls();
    assert_eq!(calls.len(), 1);
    assert!(calls[0].0.contains("deepseek"), "{}", calls[0].0);
    assert_eq!(calls[0].1["model"], "deepseek-chat");
    assert_eq!(*chat.gated.borrow(), ["deepseek"]);
}

#[test]
fn a_braked_qwen_chat_asks_qwen_for_no_summary() {
    let data = root("on-qwen").join("data");
    let mut chat = Chat::new(&data);
    opened(&chat, to("qwen", "qwen-small"));
    chat.braked = vec!["qwen"];
    chat.send(ask_claude(), "ask Claude to refactor it");

    assert!(chat.calls().is_empty(), "{:?}", chat.calls());
    assert_eq!(*chat.gated.borrow(), ["qwen"]);
}

/// The front door names the fleet config's Qwen model for this machine.
#[test]
fn an_ask_sends_the_summary_to_the_fleet_configs_qwen_model() {
    let root = root("front-door");
    let data = root.join("data");
    opened(&Chat::new(&data), deepseek());
    std::fs::write(
        root.join("tools").join("fleet").join("config.json"),
        json!({"machines": {"box": {
            "qwen_model": QWEN_MODEL,
            "qwen_server_url": format!("{QWEN_URL}/v1/models")
        }}})
        .to_string(),
    )
    .unwrap();
    let fleet = FleetBridge::with_root(&root).with_env("STUB_BRAKED", "deepseek");
    assert_eq!(qwen_model(&fleet, Some("box")).as_deref(), Some(QWEN_MODEL));
    assert_eq!(qwen_model(&fleet, None), None);

    let chat = Chat::new(&data);
    let env = |_: &str| None;
    let (seen, replies) = (chat.seen.clone(), chat.replies.clone());
    let transport = move || -> Box<dyn ChatTransport> {
        Box::new(Fake {
            seen: seen.clone(),
            replies: replies.clone(),
            down: false,
        })
    };
    let seams = Seams {
        machine: Some("box"),
        small: None,
        env: &env,
        transport: &transport,
        qwen_up: &|_| false,
    };
    ask_on(
        &fleet,
        &data,
        "ask Claude about it",
        Some("t"),
        false,
        &seams,
    )
    .unwrap();
    let calls = chat.calls();
    assert_eq!(calls.len(), 1, "{calls:?}");
    assert!(calls[0].0.starts_with(QWEN_URL), "{}", calls[0].0);
    assert_eq!(calls[0].1["model"], QWEN_MODEL);
}

#[test]
fn a_move_no_model_could_summarise_says_so_in_the_reply() {
    let note = |reply: &ChatReply| {
        let json = serde_json::to_value(reply).unwrap();
        let keyed = json.get("summary_note").is_some();
        assert_eq!(keyed, reply.summary_note.is_some(), "{json}");
        reply.summary_note.clone()
    };
    let text = "The summary was not rewritten: deepseek may not spend now and local Qwen did \
                not write it. The packet carries the summary from before.";

    // A move to a Claude handoff and a move to another model, with no Qwen model named.
    for (name, route) in [
        ("note-handoff", ask_claude()),
        ("note-move", to("qwen", "q")),
    ] {
        let data = root(name).join("data");
        let mut chat = Chat::new(&data);
        opened(&chat, deepseek());
        chat.braked = vec!["deepseek"];
        chat.qwen_model = None;
        assert_eq!(
            note(&chat.send(route, "refactor it")).as_deref(),
            Some(text)
        );
    }

    // Qwen cannot be reached.
    let data = root("note-down").join("data");
    let mut chat = Chat::new(&data);
    opened(&chat, deepseek());
    chat.braked = vec!["deepseek"];
    chat.down = true;
    assert_eq!(
        note(&chat.send(ask_claude(), "refactor it")).as_deref(),
        Some(text)
    );
    // A turn after the handoff moves the chat off nothing.
    let again = chat.send(deepseek(), "and a functor");
    assert_eq!(note(&again), None, "no move off a model: {again:?}");

    // Qwen wrote the summary; then a turn with no move.
    let data = root("note-written").join("data");
    let mut chat = Chat::new(&data);
    opened(&chat, deepseek());
    assert_eq!(note(&chat.send(deepseek(), "and a functor")), None);
    chat.braked = vec!["deepseek"];
    assert_eq!(note(&chat.send(ask_claude(), "refactor it")), None);
    // No new turn since that summary: it is reused, and nothing is left to say.
    chat.qwen_model = None;
    assert_eq!(note(&chat.send(ask_claude(), "refactor it again")), None);

    // The outgoing pool may spend, but its model cannot be reached.
    let data = root("note-may-spend").join("data");
    let mut chat = Chat::new(&data);
    opened(&chat, to("qwen", "q"));
    chat.down = true;
    assert_eq!(note(&chat.send(ask_claude(), "refactor it")), None);
}
