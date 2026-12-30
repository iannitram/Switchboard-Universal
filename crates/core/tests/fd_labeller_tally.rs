//! FD-2, FD-11 (#604): what a paid labeller call spent is a row of its own on the chat's
//! thread. The fleet is the fixture stub, the transport a fake: no service is called.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde_json::{json, Value};
use switchboard_core::abilities::AbilitiesIndex;
use switchboard_core::fleet::FleetBridge;
use switchboard_core::frontdoor::adapters::ChatTransport;
use switchboard_core::frontdoor::ask::{ask_on, Asked, Seams};
use switchboard_core::frontdoor::labeller::{
    FallbackLabeller, LabelSpent, LlamaLabeller, PaidLabeller, SmallLabeller,
};
use switchboard_core::frontdoor::router::{learned_pick, BudgetGate};
use switchboard_core::frontdoor::thread::ThreadStore;
use switchboard_core::joblog::{JobRow, RowSource};
use switchboard_core::reports::from_thread;
use switchboard_core::CoreError;

const MACHINE: &str = "strix-halo";

/// Answers every post as a chat completion of `content`, with 12 tokens in and 3 out.
struct Fake(&'static str);

impl ChatTransport for Fake {
    fn post_json(&self, _url: &str, _body: &Value) -> Result<Value, CoreError> {
        Ok(json!({
            "choices": [{"message": {"content": self.0}}],
            "usage": {"prompt_tokens": 12, "completion_tokens": 3}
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

struct Down;

impl ChatTransport for Down {
    fn post_json(&self, _url: &str, _body: &Value) -> Result<Value, CoreError> {
        Err(CoreError::Refused("connection refused".to_string()))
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

struct Allowed;

impl BudgetGate for Allowed {
    fn allows(&self, _service: &str) -> bool {
        true
    }
}

fn kinds() -> Vec<String> {
    vec!["quick-lookup".to_string()]
}

fn paid(content: &'static str) -> Option<PaidLabeller> {
    let index = AbilitiesIndex::from_json(&json!({
        "quick-lookup": {"request": true, "first": ["deepseek"], "ok": {
            "deepseek": {"model": "deepseek-small"}
        }}
    }))
    .unwrap();
    PaidLabeller::new(
        &index,
        &Allowed,
        &|_| Some("test-key".to_string()),
        &move || Box::new(Fake(content)),
    )
}

fn assert_spend(spent: &LabelSpent) {
    assert_eq!(spent.service, "deepseek");
    assert_eq!(spent.model, "deepseek-small");
    assert_eq!(spent.tokens_in, Some(12));
    assert_eq!(spent.tokens_out, Some(3));
    assert!(spent.cost_usd.is_some_and(|usd| usd > 0.0), "{spent:?}");
}

#[test]
fn a_paid_call_gives_what_it_spent_once() {
    // A reply that names no kind was still paid for.
    for content in ["quick-lookup", "no idea"] {
        let paid = paid(content).unwrap();
        assert_eq!(paid.take_spent(), None);
        paid.label("Tell me a joke", &kinds());
        assert_spend(&paid.take_spent().expect("a spend"));
        assert_eq!(paid.take_spent(), None);
    }
}

#[test]
fn only_a_failed_local_labeller_leaves_a_spend() {
    let local = |transport: Box<dyn ChatTransport>| {
        LlamaLabeller::new("http://127.0.0.1:9", "qwen-small", transport)
    };
    let failed = FallbackLabeller::new(local(Box::new(Down)), || paid("quick-lookup"));
    failed.label("Tell me a joke", &kinds());
    assert_spend(&failed.take_spent().expect("a spend"));
    assert_eq!(failed.take_spent(), None);

    let answered = FallbackLabeller::new(local(Box::new(Fake("quick-lookup"))), || {
        paid("quick-lookup")
    });
    answered.label("Tell me a joke", &kinds());
    assert_eq!(answered.take_spent(), None);
}

// --- the ask ---

/// Names no kind and reports one paid call's spend, once.
struct Spending(Mutex<Option<LabelSpent>>);

impl SmallLabeller for Spending {
    fn label(&self, _message: &str, _kinds: &[String]) -> Option<String> {
        None
    }

    fn take_spent(&self) -> Option<LabelSpent> {
        self.0.lock().unwrap().take()
    }
}

fn spent() -> LabelSpent {
    LabelSpent {
        service: "gemini".to_string(),
        model: "gemini-small".to_string(),
        tokens_in: Some(12),
        tokens_out: Some(3),
        cost_usd: Some(0.001),
    }
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("sb-604-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A pipeline root under `dir` with the fixture stub and a config that names this machine's
/// qwen model and server.
fn fleet(dir: &Path) -> FleetBridge {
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
    let budget_file = root.join("answers/budget.json");
    let mut budget: Value =
        serde_json::from_str(&std::fs::read_to_string(&budget_file).unwrap()).unwrap();
    budget["qwen"] = json!({ "verdict": "on-pace", "stale": false });
    std::fs::write(&budget_file, budget.to_string()).unwrap();
    let config = json!({ "machines": { MACHINE: {
        "qwen_capable": true,
        "qwen_model": "qwen3.8-27b",
        "qwen_server_url": "http://127.0.0.1:9/v1/models"
    } } });
    std::fs::write(root.join("tools/fleet/config.json"), config.to_string()).unwrap();
    FleetBridge::with_root(&root)
}

fn ask(dir: &Path, message: &str, dry_run: bool) -> Asked {
    let env = |_: &str| None;
    let transport = || -> Box<dyn ChatTransport> { Box::new(Fake("A second checkout.")) };
    let small = Spending(Mutex::new(Some(spent())));
    let seams = Seams {
        machine: Some(MACHINE),
        small: Some(&small),
        env: &env,
        transport: &transport,
        qwen_up: &|_| false,
    };
    ask_on(
        &fleet(dir),
        &dir.join("data"),
        message,
        None,
        dry_run,
        &seams,
    )
    .unwrap()
}

fn labeller_rows(rows: &[JobRow]) -> Vec<&JobRow> {
    rows.iter()
        .filter(|row| row.role.as_deref() == Some("labeller"))
        .collect()
}

#[test]
fn an_ask_with_a_thread_logs_the_labellers_call_on_it() {
    let dir = scratch("thread");
    let id = ask(&dir, "what is a worktree", false)
        .reply
        .handoff_id
        .expect("a thread");
    let store = ThreadStore::new(&dir.join("data"));
    let rows = store.read(&id).unwrap();
    let logged = labeller_rows(&rows);
    assert_eq!(
        logged,
        [&JobRow {
            role: Some("labeller".to_string()),
            lane: Some("gemini".to_string()),
            model: Some("gemini-small".to_string()),
            tokens_in: Some(12),
            tokens_out: Some(3),
            tokens: Some(15),
            cost_usd: Some(0.001),
            handoff_id: Some(id.clone()),
            source: RowSource::Chat,
            ..JobRow::default()
        }]
    );
    assert!(labeller_rows(&store.turns(&id).unwrap()).is_empty());
    let without: Vec<JobRow> = rows
        .iter()
        .filter(|row| row.role.as_deref() != Some("labeller"))
        .cloned()
        .collect();
    assert_eq!(
        learned_pick("quick-lookup", &rows),
        learned_pick("quick-lookup", &without)
    );
}

#[test]
fn a_dry_run_and_an_ask_with_no_thread_log_no_row() {
    let dry = scratch("dry");
    ask(&dry, "what is a worktree", true);
    assert!(!dry.join("data").exists());

    let dir = scratch("none");
    let reply = ask(&dir, "ask Claude about worktrees", false).reply;
    assert_eq!(reply.handoff_id, None);
    assert!(ThreadStore::new(&dir.join("data"))
        .list()
        .unwrap()
        .is_empty());
}

#[test]
fn a_report_is_not_named_by_the_labellers_row_but_counts_its_cost() {
    let row = |role: &str, lane: &str, usd: f64| JobRow {
        role: Some(role.to_string()),
        lane: Some(lane.to_string()),
        cost_usd: Some(usd),
        source: RowSource::Chat,
        ..JobRow::default()
    };
    let answer = JobRow {
        outcome: Some("done".to_string()),
        ..row("assistant", "qwen", 0.5)
    };
    let report = from_thread("chat-1", &[answer, row("labeller", "gemini", 0.25)]);
    assert_eq!(report.cost.pool.as_deref(), Some("qwen"));
    assert_eq!(report.outcome, "done");
    assert_eq!(report.cost.usd, Some(0.75));
}
