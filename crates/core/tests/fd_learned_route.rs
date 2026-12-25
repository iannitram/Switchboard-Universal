//! FD-4: `route_with_rows` picks a request kind's model by its ratings (`learned_pick`), and
//! keeps the `first` walk when the learned model cannot be taken. The index is the stub's
//! action table and models with a few more model rows; rows and the budget gate are built in
//! code; no service is called. The last test goes through `ask::ask_on`, whose dry run reads
//! the rows from the thread store and the ledger.

use serde_json::{json, Value};
use std::path::PathBuf;
use switchboard_core::abilities::{AbilitiesIndex, FleetModels};
use switchboard_core::fleet::FleetBridge;
use switchboard_core::frontdoor::adapters::{ChatTransport, HttpChatTransport};
use switchboard_core::frontdoor::ask::{ask_on, Seams};
use switchboard_core::frontdoor::chat::ChatPick;
use switchboard_core::frontdoor::router::{
    route, route_with_rows, BudgetGate, Complexity, Pick, Route, Step,
};
use switchboard_core::frontdoor::thread::ThreadStore;
use switchboard_core::joblog::{JobRow, RowSource};

const GEMINI_MODEL: &str = "gemini-3.8-flash-medium";
const QWEN_MODEL: &str = "qwen3.8-27b";
const DEEPSEEK_MODEL: &str = "deepseek/deepseek-flash";
const CLAUDE_MODEL: &str = "claude-haiku-5-5";

/// An ask the rules label `quick-lookup` (`first`: qwen, gemini).
const LOOKUP: &str = "define entropy";
/// An explicit ask for `web`, so `web-research` (`first`: chatgpt, gemini).
const WEB: &str = "search the web for tide tables";

struct Braked(Vec<&'static str>);

impl BudgetGate for Braked {
    fn allows(&self, service: &str) -> bool {
        !self.0.contains(&service)
    }
}

fn index() -> AbilitiesIndex {
    let stub = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fleet-stub");
    let text = std::fs::read_to_string(stub.join("answers/actions.json")).unwrap();
    let mut value: Value = serde_json::from_str(&text).unwrap();
    // A model row outside `first`, and one for the Claude subscription.
    value["quick-lookup"]["ok"]["claude"] = json!({ "model": CLAUDE_MODEL });
    let models = FleetModels::read(&FleetBridge::with_root(&stub), Some("strix-halo")).unwrap();
    AbilitiesIndex::from_json_with(&value, &models).unwrap()
}

fn rated(kind: &str, pool: &str, model: &str, count: usize) -> Vec<JobRow> {
    (0..count)
        .map(|_| JobRow {
            kind: Some(kind.to_string()),
            lane: Some(pool.to_string()),
            model: Some(model.to_string()),
            rating: Some("up".to_string()),
            source: RowSource::Chat,
            ..JobRow::default()
        })
        .collect()
}

/// `route_with_rows`, checked against `route` for the same ask with no rows.
fn go(message: &str, braked: &[&'static str], rows: &[JobRow]) -> Route {
    let (index, gate) = (index(), Braked(braked.to_vec()));
    let small = Complexity::Small;
    assert_eq!(
        route(message, &index, &gate, small, None),
        route_with_rows(message, &index, &gate, small, None, &[]),
    );
    route_with_rows(message, &index, &gate, small, None, rows)
}

fn service(service: &str, model: &str) -> Pick {
    Pick::Service {
        service: service.to_string(),
        model: model.to_string(),
    }
}

#[test]
fn six_rated_rows_move_the_pick_and_five_do_not() {
    let five = rated("quick-lookup", "gemini", GEMINI_MODEL, 5);
    let r = go(LOOKUP, &[], &five);
    assert_eq!(r, go(LOOKUP, &[], &[]));
    assert_eq!(r.pick, service("qwen", QWEN_MODEL));

    let six = rated("quick-lookup", "gemini", GEMINI_MODEL, 6);
    let r = go(LOOKUP, &[], &six);
    assert_eq!(
        r.step,
        Step::Labeller {
            kind: "quick-lookup".to_string()
        }
    );
    assert_eq!(r.kind.as_deref(), Some("quick-lookup"));
    assert_eq!(r.pick, service("gemini", GEMINI_MODEL));
}

#[test]
fn an_explicit_ask_picks_by_the_ratings_too() {
    assert_eq!(go(WEB, &[], &[]).pick, service("chatgpt", "gpt-6-luna"));
    let six = rated("web-research", "gemini", GEMINI_MODEL, 6);
    let r = go(WEB, &[], &six);
    assert!(matches!(r.step, Step::ExplicitAsk { .. }));
    assert_eq!(r.pick, service("gemini", GEMINI_MODEL));
}

#[test]
fn a_braked_learned_pool_leaves_the_first_list() {
    let six = rated("quick-lookup", "gemini", GEMINI_MODEL, 6);
    let r = go(LOOKUP, &["gemini"], &six);
    assert_eq!(r.pick, service("qwen", QWEN_MODEL));
}

#[test]
fn fallback_rows_and_rows_for_another_model_change_nothing() {
    let mut fallback = rated("quick-lookup", "gemini", GEMINI_MODEL, 6);
    for row in &mut fallback {
        row.fallback = Some("gemini".to_string());
    }
    assert_eq!(go(LOOKUP, &[], &fallback).pick, service("qwen", QWEN_MODEL));

    let other = rated("quick-lookup", "gemini", "gemini-2.0-old", 6);
    assert_eq!(go(LOOKUP, &[], &other).pick, service("qwen", QWEN_MODEL));

    // A pool the index gives the kind no model for.
    let no_row = rated("quick-lookup", "deepseek", DEEPSEEK_MODEL, 6);
    assert_eq!(go(LOOKUP, &[], &no_row).pick, service("qwen", QWEN_MODEL));
}

/// A gate that fails the test when it is asked about a pool other than these.
struct Knows(&'static [&'static str]);

impl BudgetGate for Knows {
    fn allows(&self, service: &str) -> bool {
        assert!(self.0.contains(&service), "asked about {service}");
        true
    }
}

#[test]
fn the_gate_is_not_asked_about_a_pool_the_index_does_not_give_the_kind() {
    let gate = Knows(&["qwen", "gemini"]);
    let gone = rated("quick-lookup", "retired", "old-model", 6);
    let r = route_with_rows(LOOKUP, &index(), &gate, Complexity::Small, None, &gone);
    assert_eq!(r.pick, service("qwen", QWEN_MODEL));
}

#[test]
fn a_learned_pick_on_claude_is_a_handoff() {
    let six = rated("quick-lookup", "claude", CLAUDE_MODEL, 6);
    let r = go(LOOKUP, &[], &six);
    assert!(matches!(r.pick, Pick::ClaudeHandoff(_)), "{:?}", r.pick);
    let r = go(LOOKUP, &["claude"], &six);
    assert_eq!(r.pick, service("qwen", QWEN_MODEL));
}

#[test]
fn a_dry_run_ask_picks_by_the_rows_of_the_threads_and_the_ledger() {
    let dir = std::env::temp_dir().join(format!("sb-fd594-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let stub = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fleet-stub");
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
    // A dry run reads `fleet budget --json`, which names the local qwen pool too; the learned
    // pool (gemini) needs a reading under budget.
    let budget_file = root.join("answers/budget.json");
    let mut budget: Value =
        serde_json::from_str(&std::fs::read_to_string(&budget_file).unwrap()).unwrap();
    budget["qwen"] = json!({ "verdict": "on-pace", "stale": false });
    budget["gemini"] = json!({ "verdict": "on-pace", "stale": false });
    std::fs::write(&budget_file, budget.to_string()).unwrap();
    let config = json!({ "machines": { "strix-halo": {
        "qwen_model": QWEN_MODEL,
        "qwen_server_url": "http://127.0.0.1:9/v1/models"
    } } });
    std::fs::write(root.join("tools/fleet/config.json"), config.to_string()).unwrap();

    let state = dir.join("state");
    let data = dir.join("data");
    let route = || {
        let env =
            |name: &str| (name == "FLEET_STATE_DIR").then(|| state.to_string_lossy().into_owned());
        let transport = || -> Box<dyn ChatTransport> { Box::new(HttpChatTransport::new()) };
        let seams = Seams {
            machine: Some("strix-halo"),
            small: None,
            env: &env,
            transport: &transport,
            qwen_up: &|_| false,
        };
        let fleet = FleetBridge::with_root(&root);
        ask_on(&fleet, &data, LOOKUP, None, true, &seams)
            .unwrap()
            .reply
            .route
            .pick
    };
    let picked = |service: &str, model: &str| ChatPick::Service {
        service: service.to_string(),
        model: model.to_string(),
    };
    let store = ThreadStore::new(&data);
    let rows = rated("quick-lookup", "gemini", GEMINI_MODEL, 6);

    // No thread and no ledger file, then five rated rows: the `first` list's pick.
    assert_eq!(route(), picked("qwen", QWEN_MODEL));
    store.append_all("chat-a", &rows[..5]).unwrap();
    assert_eq!(route(), picked("qwen", QWEN_MODEL));
    // The sixth, in another thread.
    store.append_all("chat-b", &rows[5..]).unwrap();
    assert_eq!(route(), picked("gemini", GEMINI_MODEL));

    // Fourteen ledger rows of the kind make twenty, so N is 7 and six rated rows are too few.
    let ledger: String = (0..14)
        .map(|i| format!("{{\"event\":\"end\",\"id\":\"j{i}\",\"kind\":\"quick-lookup\"}}\n"))
        .collect();
    std::fs::create_dir_all(state.join("ledger")).unwrap();
    std::fs::write(state.join("ledger/box.jsonl"), ledger).unwrap();
    assert_eq!(route(), picked("qwen", QWEN_MODEL));
}
