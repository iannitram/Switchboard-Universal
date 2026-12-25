//! WAIT-1, FD-8 (#619): a Claude handoff that cannot be added to Waiting on you is still handed
//! off, and the chat reply carries one line that says so.

use std::path::{Path, PathBuf};

use serde_json::{json, Value};
use switchboard_core::frontdoor::adapters::ChatTransport;
use switchboard_core::frontdoor::answer::{answer_route, AnswerContext, ChatReply};
use switchboard_core::frontdoor::chat::{ChatPick, ChatRoute};
use switchboard_core::CoreError;

const NOTE: &str = "This handoff could not be added to Waiting on you: ";

fn data_dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sb-619-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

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

/// Makes the Waiting on you list unreadable: a text that is not JSON, on every platform.
fn unlist(data: &Path) {
    let local = data.join("waiting/local.json");
    std::fs::create_dir_all(local.parent().unwrap()).unwrap();
    std::fs::write(local, "[1, 2").unwrap();
}

fn qwen() -> ChatPick {
    ChatPick::Service {
        service: "qwen".to_string(),
        model: "qwen-small".to_string(),
    }
}

fn assert_note(reply: &ChatReply) {
    let note = reply.handoff_note.as_deref().expect("a handoff note");
    assert!(note.starts_with(NOTE), "{note}");
    assert!(note.contains("local.json"), "{note}");
    let json = serde_json::to_value(reply).unwrap();
    assert_eq!(json["handoff_note"], note);
}

fn assert_no_note(reply: &ChatReply) {
    assert_eq!(reply.handoff_note, None);
    let json = serde_json::to_value(reply).unwrap();
    assert!(json.get("handoff_note").is_none(), "{json}");
}

#[test]
fn a_handoff_outside_a_chat_says_it_is_not_listed() {
    let data = data_dir("new");
    unlist(&data);
    let reply = answer(&data, claude(), "plan the rewrite", None);
    assert!(matches!(reply.route.pick, ChatPick::ClaudeHandoff { .. }));
    assert_note(&reply);
}

#[test]
fn a_moved_chats_handoff_says_it_and_keeps_its_packet() {
    let data = data_dir("moved");
    answer(&data, qwen(), "what is a monad", Some("t-1"));
    unlist(&data);
    let reply = answer(&data, claude(), "refactor it", Some("t-1"));
    assert!(reply
        .packet
        .as_deref()
        .is_some_and(|p| p.ends_with("\n\nAsk\nrefactor it")));
    assert_note(&reply);
}

#[test]
fn the_note_holds_none_of_the_asks_words() {
    let data = data_dir("words");
    answer(&data, qwen(), "what is a monad", Some("t-1"));
    unlist(&data);
    for thread in [None, Some("t-1")] {
        let reply = answer(&data, claude(), "plan the secret rewrite", thread);
        let note = reply.handoff_note.expect("a handoff note");
        assert!(!note.contains("secret"), "{note}");
    }
}

#[test]
fn a_listed_handoff_an_answer_and_a_queued_ask_have_no_note() {
    let data = data_dir("listed");
    assert_no_note(&answer(&data, qwen(), "what is a monad", Some("t-1")));
    assert_no_note(&answer(&data, claude(), "plan the rewrite", None));
    assert_no_note(&answer(&data, claude(), "refactor it", Some("t-1")));
    let wait = ChatPick::Wait {
        reason: "nothing is in budget".to_string(),
    };
    assert_no_note(&answer(&data, wait, "and later", None));
}
