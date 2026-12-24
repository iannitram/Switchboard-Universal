//! #582 (AUTO-1, FD-3): the summary a move asks the outgoing model to rewrite spends that
//! model's pool, so it is asked for only when `AnswerContext::may_spend` allows that service.
//! When it does not, the stored summary is kept as it is and the move goes on. The fleet is a
//! stub; the chat transport is a fake. No service is called.

use serde_json::{json, Value};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use switchboard_core::fleet::FleetBridge;
use switchboard_core::frontdoor::adapters::ChatTransport;
use switchboard_core::frontdoor::answer::{answer_route, AnswerContext, ChatReply};
use switchboard_core::frontdoor::ask::{ask_on, Seams};
use switchboard_core::frontdoor::chat::{ChatPick, ChatRoute};
use switchboard_core::frontdoor::thread::ThreadStore;
use switchboard_core::joblog::JobRow;
use switchboard_core::CoreError;

const FLEET: &str = r#"import os, sys
if sys.argv[1:2] == ["actions"]:
    sys.stdout.write("{}")
    sys.exit(0)
if sys.argv[1:3] == ["budget", "allow"]:
    braked = os.environ.get("STUB_BRAKED", "").split(",")
    sys.exit(75 if sys.argv[3] in braked else 0)
sys.exit(2)
"#;

fn root(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sb-summary-budget-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("tools").join("fleet")).unwrap();
    std::fs::write(d.join("tools").join("fleet").join("fleet.py"), FLEET).unwrap();
    d
}

// --- the fake chat services ---

type Seen = Arc<Mutex<Vec<(String, Value)>>>;

/// Answers every call with the next of `replies` (the last one again when they run out).
struct Fake {
    seen: Seen,
    replies: Arc<Mutex<Vec<String>>>,
}

impl ChatTransport for Fake {
    fn post_json(&self, url: &str, body: &Value) -> Result<Value, CoreError> {
        self.seen
            .lock()
            .unwrap()
            .push((url.to_string(), body.clone()));
        let mut replies = self.replies.lock().unwrap();
        let text = if replies.len() > 1 {
            replies.remove(0)
        } else {
            replies[0].clone()
        };
        Ok(json!({"choices": [{"message": {"content": text}}]}))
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
            braked: Vec::new(),
            gated: RefCell::default(),
        }
    }

    fn replies(&self, replies: &[&str]) {
        *self.replies.lock().unwrap() = replies.iter().map(|r| r.to_string()).collect();
    }

    fn send(&self, route: ChatRoute, message: &str, id: Option<&str>) -> ChatReply {
        let env = |name: &str| (name == "DEEPSEEK_API_KEY").then(|| "test-key".to_string());
        let (seen, replies) = (self.seen.clone(), self.replies.clone());
        let transport = move || -> Box<dyn ChatTransport> {
            Box::new(Fake {
                seen: seen.clone(),
                replies: replies.clone(),
            })
        };
        let may_spend = |service: &str| {
            self.gated.borrow_mut().push(service.to_string());
            !self.braked.contains(&service)
        };
        let ctx = AnswerContext {
            data_dir: &self.data,
            qwen_base_url: Some("http://127.0.0.1:8080"),
            env: &env,
            transport: &transport,
            may_spend: &may_spend,
        };
        answer_route(route, message, id, &ctx).unwrap()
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

fn qwen() -> ChatRoute {
    to("qwen", "qwen-small")
}

/// The system prompt and the non-system contents of one sent request.
fn sent(body: &Value) -> (String, Vec<String>) {
    let messages = body["messages"].as_array().unwrap();
    let system = messages
        .iter()
        .find(|m| m["role"] == "system")
        .map(|m| m["content"].as_str().unwrap().to_string())
        .unwrap_or_default();
    let rest = messages
        .iter()
        .filter(|m| m["role"] != "system")
        .map(|m| m["content"].as_str().unwrap().to_string())
        .collect();
    (system, rest)
}

/// A thread `t` that qwen answered once: "what is a monad".
fn opened(data: &Path, chat: &Chat) {
    chat.replies(&["A monad is a monoid."]);
    chat.send(qwen(), "what is a monad", Some("t"));
    assert!(data.join("threads").join("t.jsonl").exists());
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

fn deepseek() -> ChatRoute {
    to("deepseek", "deepseek-chat")
}

fn rows_of(data: &Path, role: &str) -> Vec<JobRow> {
    ThreadStore::new(data)
        .read("t")
        .unwrap()
        .into_iter()
        .filter(|r| r.role.as_deref() == Some(role))
        .collect()
}

#[test]
fn a_move_off_a_braked_pool_asks_it_for_no_summary() {
    let data = root("braked").join("data");
    let mut chat = Chat::new(&data);
    opened(&data, &chat);
    chat.braked = vec!["qwen"];
    let before = chat.calls().len();
    chat.replies(&["A functor maps."]);
    let reply = chat.send(deepseek(), "what is a functor", Some("t"));

    let calls = chat.calls()[before..].to_vec();
    assert_eq!(calls.len(), 1, "the answer alone: {calls:?}");
    assert!(calls[0].0.contains("deepseek"), "{}", calls[0].0);
    let (system, contents) = sent(&calls[0].1);
    assert_eq!(contents, ["what is a functor"]);
    assert!(
        system.contains("Last turns\nuser: what is a monad\nassistant: A monad is a monoid."),
        "{system}"
    );
    assert_eq!(reply.text.as_deref(), Some("A functor maps."));
    assert_eq!(reply.moved_from.as_deref(), Some("qwen qwen-small"));
    let moves = rows_of(&data, "move");
    assert_eq!(moves.len(), 1);
    assert_eq!(moves[0].moved_from.as_deref(), Some("qwen qwen-small"));
    assert_eq!(moves[0].lane.as_deref(), Some("deepseek"));
    let summary = rows_of(&data, "summary");
    assert_eq!(summary.len(), 1);
    assert_eq!(summary[0].text.as_deref(), Some(""), "it had none");
    assert_eq!(summary[0].covers_turns, None);
    assert_eq!(summary[0].covers_hash, None);
}

#[test]
fn the_stored_summary_and_what_it_covers_are_kept() {
    let data = root("kept").join("data");
    let mut chat = Chat::new(&data);
    opened(&data, &chat);
    chat.replies(&["We talked about monads."]);
    chat.send(ask_claude(), "ask Claude to refactor it", Some("t"));
    chat.replies(&["A functor maps."]);
    chat.send(qwen(), "and a functor", Some("t"));
    let stored = rows_of(&data, "summary").remove(0);
    assert_eq!(stored.covers_turns, Some(2));

    chat.braked = vec!["qwen"];
    let before = chat.calls().len();
    let reply = chat.send(ask_claude(), "ask Claude about both", Some("t"));
    assert_eq!(chat.calls().len(), before, "no model is asked");
    assert!(reply
        .packet
        .unwrap()
        .starts_with("Summary\nWe talked about monads."));
    let summary = rows_of(&data, "summary").remove(0);
    assert_eq!(summary.text, stored.text);
    assert_eq!(summary.covers_turns, stored.covers_turns);
    assert_eq!(summary.covers_hash, stored.covers_hash);
}

#[test]
fn a_pool_that_may_spend_is_asked_for_the_summary_then_the_answer() {
    let data = root("allowed").join("data");
    let chat = Chat::new(&data);
    opened(&data, &chat);
    let before = chat.calls().len();
    chat.replies(&["Monads.", "A functor maps."]);
    chat.send(deepseek(), "what is a functor", Some("t"));
    let calls = chat.calls()[before..].to_vec();
    assert_eq!(calls.len(), 2, "one summary ask, one answer: {calls:?}");
    assert!(calls[0].0.starts_with("http://127.0.0.1:8080"));
    assert!(calls[1].0.contains("deepseek"), "{}", calls[1].0);
}

#[test]
fn the_gate_is_asked_once_in_a_move_and_only_for_the_outgoing_service() {
    let data = root("asked").join("data");
    let chat = Chat::new(&data);
    opened(&data, &chat);
    chat.send(qwen(), "and a functor", Some("t"));
    assert!(chat.gated.borrow().is_empty(), "no move, no question");

    // The summary leaves the link out and is asked twice: the gate still once.
    chat.replies(&["Read file:///srv/a.txt"]);
    chat.send(qwen(), "what should I read", Some("t"));
    chat.replies(&["Advice.", "Advice: file:///srv/a.txt", "Moved."]);
    chat.send(deepseek(), "thanks", Some("t"));
    assert_eq!(*chat.gated.borrow(), ["qwen"]);

    // A cached summary is reused: nothing is asked.
    let data = root("cached").join("data");
    let chat = Chat::new(&data);
    opened(&data, &chat);
    chat.send(ask_claude(), "ask Claude to refactor it", Some("t"));
    chat.send(ask_claude(), "ask Claude again", Some("t"));
    assert_eq!(*chat.gated.borrow(), ["qwen"]);
}

/// The front door passes `fleet budget allow <service>` as the gate.
#[test]
fn an_ask_asks_the_fleet_before_the_outgoing_model_writes_the_summary() {
    for (name, braked, summaries) in [("fleet-open", "", 1), ("fleet-braked", "qwen", 0)] {
        let root = root(name);
        let data = root.join("data");
        opened(&data, &Chat::new(&data));
        std::fs::write(
            root.join("tools").join("fleet").join("config.json"),
            json!({"machines": {"box": {"qwen_server_url": "http://127.0.0.1:9/v1/models"}}})
                .to_string(),
        )
        .unwrap();
        let chat = Chat::new(&data);
        let env = |_: &str| None;
        let (seen, replies) = (chat.seen.clone(), chat.replies.clone());
        let transport = move || -> Box<dyn ChatTransport> {
            Box::new(Fake {
                seen: seen.clone(),
                replies: replies.clone(),
            })
        };
        let seams = Seams {
            machine: Some("box"),
            small: None,
            env: &env,
            transport: &transport,
            qwen_up: &|_| false,
        };
        let fleet = FleetBridge::with_root(&root).with_env("STUB_BRAKED", braked);
        let asked = ask_on(
            &fleet,
            &data,
            "ask Claude about it",
            Some("t"),
            false,
            &seams,
        )
        .unwrap();
        assert_eq!(asked.reply.moved_from.as_deref(), Some("qwen qwen-small"));
        assert_eq!(chat.calls().len(), summaries, "{name}");
    }
}
