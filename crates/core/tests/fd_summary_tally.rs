//! #583 (FD-11): the call that rewrites the rolling summary at a move is logged: its tokens and
//! cost are tallied on the thread's one summary row, as a running total over every move, so a
//! thread's totals in Reports count it. The chat transport is a fake with a usage block. No
//! service is called.

use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use switchboard_core::frontdoor::adapters::ChatTransport;
use switchboard_core::frontdoor::answer::{
    answer_route, send_thread_as_job, AnswerContext, ChatReply,
};
use switchboard_core::frontdoor::chat::{ChatPick, ChatRoute};
use switchboard_core::frontdoor::thread::ThreadStore;
use switchboard_core::joblog::JobRow;
use switchboard_core::reports::from_thread;
use switchboard_core::CoreError;

fn data_dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sb-summary-tally-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

// --- the fake chat services ---

type Seen = Arc<Mutex<Vec<(String, Value)>>>;

/// The reply that makes a call fail: the service cannot be reached.
const DOWN: &str = "(down)";

/// Answers every call with the next of `replies` (the last one again when they run out), each
/// with a usage of 10 tokens in and 4 out.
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
        if text == DOWN {
            return Err(CoreError::Refused("unreachable".to_string()));
        }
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
    /// What `may_spend` answers.
    may_spend: bool,
}

impl Chat {
    fn new(data: &Path) -> Self {
        Chat {
            data: data.to_path_buf(),
            seen: Seen::default(),
            replies: Arc::new(Mutex::new(vec!["ok".to_string()])),
            may_spend: true,
        }
    }

    fn replies(&self, replies: &[&str]) {
        *self.replies.lock().unwrap() = replies.iter().map(|r| r.to_string()).collect();
    }

    fn send(&self, route: ChatRoute, message: &str, id: Option<&str>) -> ChatReply {
        self.with(|ctx| answer_route(route, message, id, ctx).unwrap())
    }

    /// Runs `with` over this chat's answer context.
    fn with<T>(&self, with: impl FnOnce(&AnswerContext) -> T) -> T {
        let env = |name: &str| (name == "DEEPSEEK_API_KEY").then(|| "test-key".to_string());
        let (seen, replies) = (self.seen.clone(), self.replies.clone());
        let transport = move || -> Box<dyn ChatTransport> {
            Box::new(Fake {
                seen: seen.clone(),
                replies: replies.clone(),
            })
        };
        with(&AnswerContext {
            data_dir: &self.data,
            qwen_base_url: Some("http://127.0.0.1:8080"),
            qwen_model: None,
            env: &env,
            transport: &transport,
            may_spend: &|_| self.may_spend,
        })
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

/// A thread `t` that `route`'s model answered once.
fn opened_on(chat: &Chat, route: ChatRoute) {
    chat.replies(&["A monad is a monoid."]);
    chat.send(route, "what is a monad", Some("t"));
}

fn summary(data: &Path) -> JobRow {
    let mut rows: Vec<JobRow> = ThreadStore::new(data)
        .read("t")
        .unwrap()
        .into_iter()
        .filter(|r| r.role.as_deref() == Some("summary"))
        .collect();
    assert_eq!(rows.len(), 1);
    rows.remove(0)
}

fn tally(row: &JobRow) -> (Option<u64>, Option<u64>, Option<u64>) {
    (row.tokens_in, row.tokens_out, row.tokens)
}

/// What deepseek's adapter costs one call of 10 tokens in and 4 out.
const DEEPSEEK_CALL_USD: f64 = (10.0 * 0.27 + 4.0 * 1.10) / 1_000_000.0;

fn costs(row: &JobRow, calls: f64) {
    let cost = row.cost_usd.expect("a cost");
    assert!((cost - calls * DEEPSEEK_CALL_USD).abs() < 1e-12, "{cost}");
}

#[test]
fn a_move_tallies_the_summary_call_on_the_summary_row() {
    let data = data_dir("one");
    let chat = Chat::new(&data);
    opened_on(&chat, deepseek());
    let answered = ThreadStore::new(&data).turns("t").unwrap()[1].clone();
    chat.replies(&["Monads.", "A functor maps."]);
    chat.send(qwen(), "what is a functor", Some("t"));
    let row = summary(&data);
    assert_eq!(tally(&row), (Some(10), Some(4), Some(14)));
    assert_eq!(
        row.cost_usd, answered.cost_usd,
        "the same call, the same cost"
    );
    costs(&row, 1.0);
    assert_eq!(row.lane.as_deref(), Some("deepseek"));
    assert_eq!(row.model.as_deref(), Some("deepseek-chat"));
}

#[test]
fn a_summary_asked_for_twice_tallies_both_calls() {
    let data = data_dir("twice");
    let chat = Chat::new(&data);
    chat.replies(&["Read file:///srv/a.txt first."]);
    chat.send(deepseek(), "what should I read", Some("t"));
    chat.replies(&["Advice.", "Advice: file:///srv/a.txt", "Moved."]);
    chat.send(qwen(), "thanks", Some("t"));
    let row = summary(&data);
    assert_eq!(tally(&row), (Some(20), Some(8), Some(28)));
    costs(&row, 2.0);
}

#[test]
fn a_second_ask_that_fails_leaves_the_first_calls_tally() {
    let data = data_dir("second-down");
    let chat = Chat::new(&data);
    chat.replies(&["Read file:///srv/a.txt first."]);
    chat.send(deepseek(), "what should I read", Some("t"));
    chat.replies(&["Advice.", DOWN, "Moved."]);
    chat.send(qwen(), "thanks", Some("t"));
    assert_eq!(tally(&summary(&data)), (Some(10), Some(4), Some(14)));
}

#[test]
fn a_second_move_adds_its_call_and_a_reused_summary_adds_none() {
    let data = data_dir("running");
    let chat = Chat::new(&data);
    opened_on(&chat, deepseek());
    chat.replies(&["Monads.", "A functor maps."]);
    chat.send(qwen(), "what is a functor", Some("t"));
    chat.replies(&["Monads, functors.", "A monoid combines."]);
    chat.send(deepseek(), "and a monoid", Some("t"));
    // One call by deepseek, then one by qwen, which costs nothing.
    let row = summary(&data);
    assert_eq!(tally(&row), (Some(20), Some(8), Some(28)));
    costs(&row, 1.0);

    chat.replies(&["All three."]);
    chat.send(ask_claude(), "ask Claude about it", Some("t"));
    let asked = summary(&data);
    assert_eq!(tally(&asked), (Some(30), Some(12), Some(42)));
    costs(&asked, 2.0);
    // No new turn: the summary is reused and the numbers stay.
    chat.send(ask_claude(), "ask Claude again", Some("t"));
    let reused = summary(&data);
    assert_eq!(tally(&reused), tally(&asked));
    assert_eq!(reused.cost_usd, asked.cost_usd);
}

#[test]
fn a_move_with_no_summary_call_keeps_the_stored_numbers() {
    for (name, down, may_spend) in [("down", true, true), ("braked", false, false)] {
        // A thread that had none stays with none.
        let data = data_dir(&format!("none-{name}"));
        let mut chat = Chat::new(&data);
        opened_on(&chat, deepseek());
        chat.may_spend = may_spend;
        let replies: &[&str] = if down { &[DOWN, "Moved."] } else { &["Moved."] };
        chat.replies(replies);
        chat.send(qwen(), "go on", Some("t"));
        let row = summary(&data);
        assert_eq!(tally(&row), (None, None, None), "{name}");
        assert_eq!(row.cost_usd, None, "{name}");

        // A thread that had some keeps them.
        let data = data_dir(&format!("kept-{name}"));
        let mut chat = Chat::new(&data);
        opened_on(&chat, deepseek());
        chat.replies(&["Monads.", "A functor maps."]);
        chat.send(qwen(), "what is a functor", Some("t"));
        let stored = summary(&data);
        chat.may_spend = may_spend;
        chat.replies(replies);
        chat.send(deepseek(), "and a monoid", Some("t"));
        let row = summary(&data);
        assert_eq!(tally(&row), (Some(10), Some(4), Some(14)), "{name}");
        assert_eq!(row.cost_usd, stored.cost_usd, "{name}");
    }
}

#[test]
fn the_threads_report_counts_the_summary_call() {
    let data = data_dir("report");
    let chat = Chat::new(&data);
    opened_on(&chat, deepseek());
    chat.replies(&["Monads.", "A functor maps."]);
    chat.send(qwen(), "what is a functor", Some("t"));
    let report = from_thread("t", &ThreadStore::new(&data).read("t").unwrap());
    // Two answers and the summary call, 14 tokens each.
    assert_eq!(report.cost.tokens, Some(42));
    let usd = report.cost.usd.expect("a cost");
    assert!((usd - 2.0 * DEEPSEEK_CALL_USD).abs() < 1e-12, "{usd}");
}

/// A move that fails after its summary was written: the call is tallied and the summary kept, no
/// move or turn is stored, and the next try reuses the summary without a second call.
#[test]
fn a_move_that_fails_keeps_the_summary_calls_tally() {
    for as_job in [false, true] {
        let data = data_dir(&format!("failed-{as_job}"));
        let chat = Chat::new(&data);
        opened_on(&chat, deepseek());
        let before = ThreadStore::new(&data).read("t").unwrap();
        let refused = Err(CoreError::Refused("unreachable".to_string()));
        chat.replies(&["Monads.", DOWN]);
        if as_job {
            let sent = chat.with(|ctx| {
                send_thread_as_job("t", "web-research", "find it", "why", ctx, &mut |_| {
                    Err(CoreError::Refused("unreachable".to_string()))
                })
            });
            assert_eq!(sent, refused.map(|()| Value::Null));
        } else {
            let sent = chat.with(|ctx| answer_route(qwen(), "go on", Some("t"), ctx));
            assert_eq!(sent.map(|_| ()), refused);
        }
        let row = summary(&data);
        assert_eq!(row.text.as_deref(), Some("Monads."));
        assert_eq!(row.covers_turns, Some(2));
        assert_eq!(tally(&row), (Some(10), Some(4), Some(14)));
        costs(&row, 1.0);
        let mut rest = ThreadStore::new(&data).read("t").unwrap();
        rest.retain(|r| r.role.as_deref() != Some("summary"));
        assert_eq!(rest, before, "no move and no turn is stored");

        let calls = chat.seen.lock().unwrap().len();
        chat.replies(&["Going on."]);
        let reply = chat.send(qwen(), "go on", Some("t"));
        assert_eq!(reply.moved_from.as_deref(), Some("deepseek deepseek-chat"));
        assert_eq!(chat.seen.lock().unwrap().len(), calls + 1, "the answer");
        assert_eq!(tally(&summary(&data)), tally(&row));
        costs(&summary(&data), 1.0);
    }
}
