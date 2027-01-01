//! Integration tests for `local_model`/`local_server_url`/`ok.local` llama-server compatibility
//! and `OpenRouterAdapter` (`OPENROUTER_API_KEY`) support.

use serde_json::{json, Value};
use std::sync::{Arc, Mutex};
use switchboard_core::abilities::{AbilitiesIndex, FleetModels};
use switchboard_core::frontdoor::adapters::{
    ChatAdapter, ChatTransport, OpenRouterAdapter, QwenAdapter,
};
use switchboard_core::frontdoor::answer::{key_var, qwen_base_from_config};
use switchboard_core::frontdoor::chat::{SnapshotGate, AUTO_READ_POOLS};
use switchboard_core::frontdoor::packet::Turn;
use switchboard_core::frontdoor::router::BudgetGate;
use switchboard_core::it::{read_loadout, ProbeResult, ProbeRunner};
use switchboard_core::platform::{loadout_probes, Os, Probe};
use switchboard_core::CoreError;

type RecordedCall = (String, Vec<(String, String)>, Value);
type RecordedCalls = Arc<Mutex<Vec<RecordedCall>>>;

#[derive(Default)]
struct RecordingTransport {
    calls: RecordedCalls,
    reply: Mutex<Option<Result<Value, CoreError>>>,
}

impl RecordingTransport {
    fn returning(reply: Result<Value, CoreError>) -> (Self, RecordedCalls) {
        let calls = Arc::new(Mutex::new(Vec::new()));
        (
            Self {
                calls: Arc::clone(&calls),
                reply: Mutex::new(Some(reply)),
            },
            calls,
        )
    }
}

impl ChatTransport for RecordingTransport {
    fn post_json(&self, url: &str, body: &Value) -> Result<Value, CoreError> {
        self.calls
            .lock()
            .unwrap()
            .push((url.to_string(), Vec::new(), body.clone()));
        self.reply
            .lock()
            .unwrap()
            .take()
            .unwrap_or_else(|| Err(CoreError::Refused("no stub reply".to_string())))
    }

    fn post_json_headers(
        &self,
        url: &str,
        headers: &[(String, String)],
        body: &Value,
    ) -> Result<Value, CoreError> {
        self.calls
            .lock()
            .unwrap()
            .push((url.to_string(), headers.to_vec(), body.clone()));
        self.reply
            .lock()
            .unwrap()
            .take()
            .unwrap_or_else(|| Err(CoreError::Refused("no stub reply".to_string())))
    }
}

#[test]
fn fleet_models_and_abilities_accept_local_model_and_local_server_url() {
    let config = json!({
        "machines": {
            "workstation": {
                "local_model": "qwen4-35b-a3b",
                "local_server_url": "http://127.0.0.1:8082/v1/models"
            },
            "legacy": {
                "qwen_model": "qwen3-30b",
                "local_model": "ignored-fallback",
                "qwen_server_url": "http://127.0.0.1:1234/v1/models",
                "local_server_url": "http://127.0.0.1:8082/v1/models"
            }
        }
    });

    let models = FleetModels::from_config(&config, Some("workstation"));
    assert_eq!(models.qwen.as_deref(), Some("qwen4-35b-a3b"));
    assert_eq!(
        FleetModels::qwen_server_url(&config, Some("workstation")).as_deref(),
        Some("http://127.0.0.1:8082/v1/models")
    );
    assert_eq!(
        FleetModels::qwen_endpoint(&config, Some("workstation")),
        Some((
            "qwen4-35b-a3b".to_string(),
            "http://127.0.0.1:8082".to_string()
        ))
    );
    assert_eq!(
        qwen_base_from_config(&config, Some("workstation")).as_deref(),
        Some("http://127.0.0.1:8082")
    );

    // Legacy qwen_* keys still win when both are present.
    assert_eq!(
        FleetModels::qwen_endpoint(&config, Some("legacy")),
        Some(("qwen3-30b".to_string(), "http://127.0.0.1:1234".to_string()))
    );

    let actions = json!({
        "quick-lookup": {
            "label": "Quick lookup",
            "request": true,
            "first": ["local", "gemini"],
            "ok": {
                "local": true,
                "gemini": { "model": "gemini-fast" }
            }
        }
    });
    let index = AbilitiesIndex::from_json_with(&actions, &models).unwrap();
    assert_eq!(index.model("quick-lookup", "local"), Some("qwen4-35b-a3b"));
    assert_eq!(index.model("quick-lookup", "gemini"), Some("gemini-fast"));
}

#[test]
fn qwen_adapter_for_service_local_tags_service_and_zero_cost() {
    let (transport, calls) = RecordingTransport::returning(Ok(json!({
        "choices": [{ "message": { "content": "4" } }],
        "usage": { "prompt_tokens": 10, "completion_tokens": 2 }
    })));
    let adapter = QwenAdapter::for_service("local", "http://127.0.0.1:8082/", Box::new(transport));
    let turns = [Turn {
        role: "user".to_string(),
        text: "2+2".to_string(),
    }];
    let answer = adapter.send("qwen4-35b-a3b", "system", &turns).unwrap();
    assert_eq!(answer.service, "local");
    assert_eq!(answer.model, "qwen4-35b-a3b");
    assert_eq!(answer.text, "4");
    assert_eq!(answer.cost_usd, Some(0.0));
    let calls = calls.lock().unwrap();
    assert_eq!(calls[0].0, "http://127.0.0.1:8082/v1/chat/completions");
}

#[test]
fn openrouter_adapter_sends_bearer_token_parses_cost_and_redacts_errors() {
    assert_eq!(key_var("openrouter"), Some("OPENROUTER_API_KEY"));
    assert!(AUTO_READ_POOLS.contains(&"openrouter"));

    let (transport, calls) = RecordingTransport::returning(Ok(json!({
        "choices": [{ "message": { "content": "OPENROUTER_OK" } }],
        "usage": { "prompt_tokens": 30, "completion_tokens": 4, "cost": 0.000012 }
    })));
    let adapter = OpenRouterAdapter::new(
        "https://openrouter.ai/api/v1/",
        "sk-or-test-secret",
        Box::new(transport),
    );
    let turns = [Turn {
        role: "user".to_string(),
        text: "ping".to_string(),
    }];
    let answer = adapter
        .send("qwen/qwen4-35b-a3b", "system", &turns)
        .unwrap();
    assert_eq!(answer.service, "openrouter");
    assert_eq!(answer.text, "OPENROUTER_OK");
    assert_eq!(answer.tokens_in, Some(30));
    assert_eq!(answer.tokens_out, Some(4));
    assert_eq!(answer.cost_usd, Some(0.000012));

    let calls = calls.lock().unwrap();
    assert_eq!(calls[0].0, "https://openrouter.ai/api/v1/chat/completions");
    assert_eq!(
        calls[0].1,
        vec![(
            "Authorization".to_string(),
            "Bearer sk-or-test-secret".to_string()
        )]
    );

    let (failing, _) = RecordingTransport::returning(Err(CoreError::Refused(
        "HTTP 401 for key sk-or-test-secret".to_string(),
    )));
    let adapter = OpenRouterAdapter::new(
        "https://openrouter.ai/api/v1",
        "sk-or-test-secret",
        Box::new(failing),
    );
    let err = adapter
        .send("qwen/qwen4-35b-a3b", "system", &turns)
        .unwrap_err()
        .to_string();
    assert!(!err.contains("sk-or-test-secret"), "key leaked: {err}");
    assert!(err.contains("[key]"), "expected redaction marker: {err}");
}

#[test]
fn snapshot_gate_allows_local_lane_without_paid_pool_row() {
    let gate = SnapshotGate::new(Vec::new());
    assert!(gate.allows("local"));
    assert!(gate.allows("qwen"));
    assert!(!gate.allows("openrouter"));
}

struct ModelsStub(&'static str);

impl ProbeRunner for ModelsStub {
    fn run(&self, probe: &Probe) -> ProbeResult {
        if probe.name == "llama-swap" {
            ProbeResult {
                name: probe.name.to_string(),
                exit_code: Some(0),
                stdout: self.0.to_string(),
                timed_out: false,
            }
        } else {
            ProbeResult {
                name: probe.name.to_string(),
                exit_code: None,
                stdout: String::new(),
                timed_out: false,
            }
        }
    }
}

#[test]
fn loadout_parses_llama_server_loaded_models_and_skips_unloaded() {
    let body = r#"{"data":[
        {"id":"qwen4-35b-a3b","status":{"value":"loaded"}},
        {"id":"qwen4-35b-a3b-uncensored","status":{"value":"unloaded"}}
    ]}"#;
    let loadout = read_loadout(loadout_probes(Os::Linux), &ModelsStub(body), 1_800_000_000);
    assert_eq!(loadout.models_loaded, vec!["qwen4-35b-a3b".to_string()]);
}
