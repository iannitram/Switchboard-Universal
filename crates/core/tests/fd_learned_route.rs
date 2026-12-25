//! FD-4: `route_with_rows` picks a request kind's model by its ratings (`learned_pick`), and
//! keeps the `first` walk when the learned model cannot be taken. The index is the stub's
//! action table and models with a few more model rows; rows and the budget gate are built in
//! code; no service is called.

use serde_json::{json, Value};
use std::path::PathBuf;
use switchboard_core::abilities::{AbilitiesIndex, FleetModels};
use switchboard_core::fleet::FleetBridge;
use switchboard_core::frontdoor::router::{
    route, route_with_rows, BudgetGate, Complexity, Pick, Route, Step,
};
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

#[test]
fn a_learned_pick_on_claude_is_a_handoff() {
    let six = rated("quick-lookup", "claude", CLAUDE_MODEL, 6);
    let r = go(LOOKUP, &[], &six);
    assert!(matches!(r.pick, Pick::ClaudeHandoff(_)), "{:?}", r.pick);
    let r = go(LOOKUP, &["claude"], &six);
    assert_eq!(r.pick, service("qwen", QWEN_MODEL));
}
