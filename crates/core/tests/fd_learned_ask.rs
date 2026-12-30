//! FD-4 through `ask::ask_on`, with threads the front door itself wrote: real answers rated by
//! `rate_turn`. The learned pick is the cheapest by what the rated answers cost, a paid Pool
//! outside the kind's `first` list is called only while `fleet budget allow` lets it spend, and
//! an open chat reads no rows. The fleet is a stub (`STUB_BRAKED`), the transport a fake.

use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};
use switchboard_core::fleet::FleetBridge;
use switchboard_core::frontdoor::adapters::ChatTransport;
use switchboard_core::frontdoor::ask::{ask_on, Asked, Seams};
use switchboard_core::frontdoor::chat::ChatPick;
use switchboard_core::frontdoor::rating_log::rate_turn;
use switchboard_core::frontdoor::thread::ThreadStore;
use switchboard_core::joblog::{JobRow, RowSource};
use switchboard_core::CoreError;

const MACHINE: &str = "strix-halo";
/// An ask the rules label `quick-lookup` (`first`: qwen, gemini).
const LOOKUP: &str = "define entropy";
const QWEN: (&str, &str) = ("qwen", "qwen3.8-27b");
const GEMINI: (&str, &str) = ("gemini", "gemini-3.8-flash-medium");
/// A paid Pool, not in the kind's `first` list. Its model's name sorts before gemini's.
const DEEPSEEK: (&str, &str) = ("deepseek", "deepseek/deepseek-flash");

const FLEET: &str = r#"import json, os, pathlib, sys
braked = os.environ.get("STUB_BRAKED", "").split(",")
if sys.argv[1:2] == ["actions"]:
    sys.stdout.write((pathlib.Path(__file__).parent / "actions.json").read_text())
elif sys.argv[1:3] == ["budget", "allow"]:
    sys.exit(75 if sys.argv[3] in braked else 0)
elif sys.argv[1:3] == ["budget", "--json"]:
    pools = ["claude", "claudeapi", "chatgpt", "deepseek", "gemini", "qwen"]
    sys.stdout.write(json.dumps({p: {"verdict": "brake" if p in braked else "on-pace",
                                     "reading_age_min": 5, "stale": False} for p in pools}))
else:
    sys.exit(2)
"#;

/// Answers every call and keeps its URL.
struct Fake(Arc<Mutex<Vec<String>>>);

impl ChatTransport for Fake {
    fn post_json(&self, url: &str, _body: &Value) -> Result<Value, CoreError> {
        self.0.lock().unwrap().push(url.to_string());
        Ok(json!({"choices": [{"message": {"content": "hello"}}]}))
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

struct World {
    root: PathBuf,
    called: Arc<Mutex<Vec<String>>>,
    /// How often an ask looked for the fleet ledger's folder.
    ledger_looks: Cell<usize>,
}

impl World {
    fn new(name: &str) -> World {
        let root =
            std::env::temp_dir().join(format!("sb-learned-ask-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let tools = root.join("tools").join("fleet");
        std::fs::create_dir_all(&tools).unwrap();
        std::fs::write(tools.join("fleet.py"), FLEET).unwrap();
        let actions = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/fleet-stub/answers/actions.json");
        let mut actions: Value =
            serde_json::from_str(&std::fs::read_to_string(actions).unwrap()).unwrap();
        actions["quick-lookup"]["ok"]["deepseek"] = json!({ "model": DEEPSEEK.1 });
        std::fs::write(tools.join("actions.json"), actions.to_string()).unwrap();
        let config = json!({ "machines": { MACHINE: {
            "qwen_model": QWEN.1,
            "qwen_server_url": "http://127.0.0.1:9/v1/models"
        } } });
        std::fs::write(tools.join("config.json"), config.to_string()).unwrap();
        World {
            root,
            called: Arc::default(),
            ledger_looks: Cell::new(0),
        }
    }

    fn data(&self) -> PathBuf {
        self.root.join("data")
    }

    /// Eight answers of `model`, each costing `cost`, each with a thumbs up: enough for N, which
    /// the question, answer and thumbs rows of two models raise to 8.
    fn rate_eight(&self, (service, model): (&str, &str), cost: Option<f64>) {
        for n in 0..8 {
            let thread = format!("chat-{service}-{n}");
            let row = |role: &str| JobRow {
                kind: Some("quick-lookup".to_string()),
                handoff_id: Some(thread.clone()),
                role: Some(role.to_string()),
                text: Some("text".to_string()),
                source: RowSource::Chat,
                ..JobRow::default()
            };
            let answer = JobRow {
                lane: Some(service.to_string()),
                model: Some(model.to_string()),
                cost_usd: cost,
                ..row("assistant")
            };
            ThreadStore::new(&self.data())
                .append_all(&thread, &[row("user"), answer])
                .unwrap();
            rate_turn(&self.data(), &thread, 1, "up").unwrap();
        }
    }

    fn ask(&self, braked: &str, thread: Option<&str>, dry_run: bool) -> Asked {
        let env = |name: &str| match name {
            "DEEPSEEK_API_KEY" => Some("test-key".to_string()),
            "FLEET_STATE_DIR" => {
                self.ledger_looks.set(self.ledger_looks.get() + 1);
                Some(self.root.join("state").display().to_string())
            }
            _ => None,
        };
        let called = self.called.clone();
        let transport = move || -> Box<dyn ChatTransport> { Box::new(Fake(called.clone())) };
        let seams = Seams {
            machine: Some(MACHINE),
            small: None,
            env: &env,
            transport: &transport,
            qwen_up: &|_| true,
        };
        let fleet = FleetBridge::with_root(&self.root).with_env("STUB_BRAKED", braked);
        ask_on(&fleet, &self.data(), LOOKUP, thread, dry_run, &seams).unwrap()
    }

    fn deepseek_calls(&self) -> usize {
        let called = self.called.lock().unwrap();
        called.iter().filter(|url| url.contains("deepseek")).count()
    }
}

fn picked(asked: &Asked) -> (&str, &str) {
    match &asked.reply.route.pick {
        ChatPick::Service { service, model } => (service, model),
        other => panic!("not a service: {other:?}"),
    }
}

#[test]
fn the_cheapest_is_by_what_the_rated_answers_cost() {
    let w = World::new("cheapest");
    w.rate_eight(DEEPSEEK, Some(0.01));
    assert_eq!(picked(&w.ask("", None, true)), DEEPSEEK);
    w.rate_eight(GEMINI, None);
    assert_eq!(picked(&w.ask("", None, true)), GEMINI);
}

#[test]
fn a_learned_paid_pool_is_called_only_while_its_budget_allows() {
    let w = World::new("paid");
    w.rate_eight(DEEPSEEK, Some(0.01));
    assert_eq!(picked(&w.ask("deepseek", None, true)), QWEN);
    assert_eq!(picked(&w.ask("deepseek", None, false)), QWEN);
    assert_eq!(w.deepseek_calls(), 0);
    assert_eq!(picked(&w.ask("", None, true)), DEEPSEEK);
    assert_eq!(w.deepseek_calls(), 0);
    let asked = w.ask("", None, false);
    assert_eq!(picked(&asked), DEEPSEEK);
    assert_eq!(w.deepseek_calls(), 1);
    // The open chat leaves the paid Pool as soon as it is braked.
    let thread = asked.reply.handoff_id.unwrap();
    assert_eq!(picked(&w.ask("deepseek", Some(&thread), true)), QWEN);
}

#[test]
fn a_follow_up_on_an_open_chat_reads_no_rows() {
    let w = World::new("follow-up");
    let thread = w.ask("", None, false).reply.handoff_id.unwrap();
    assert_eq!(w.ledger_looks.get(), 1);
    assert_eq!(picked(&w.ask("", Some(&thread), false)), QWEN);
    assert_eq!(w.ledger_looks.get(), 1);
}
