use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use switchboard_core::frontdoor::adapters::{
    failed_after_output, ChatTransport, AFTER_OUTPUT_PREFIX,
};
use switchboard_core::frontdoor::answer::{
    answer_fallback, answer_route, answer_with_fallbacks, AnswerContext, MOVE_ROLE,
};
use switchboard_core::frontdoor::chat::{ChatPick, ChatRoute, Fallback};
use switchboard_core::frontdoor::thread::ThreadStore;
use switchboard_core::lock::run_tag;
use switchboard_core::CoreError;

fn temp_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("sb-fd-fb-{label}-{}", run_tag()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

type StreamHandler = dyn Fn(&str, &mut dyn FnMut(&str)) -> Result<Option<serde_json::Value>, CoreError>
    + Send
    + Sync;

struct ScriptedTransport {
    calls: Arc<Mutex<Vec<String>>>,
    handler: Arc<StreamHandler>,
}

impl ChatTransport for ScriptedTransport {
    fn post_json(
        &self,
        url: &str,
        _body: &serde_json::Value,
    ) -> Result<serde_json::Value, CoreError> {
        Err(CoreError::Refused(format!("unexpected post_json to {url}")))
    }

    fn post_stream(
        &self,
        url: &str,
        _headers: &[(String, String)],
        _body: &serde_json::Value,
        on_token: &mut dyn FnMut(&str),
    ) -> Result<Option<serde_json::Value>, CoreError> {
        self.calls.lock().unwrap().push(url.to_string());
        (self.handler)(url, on_token)
    }
}

fn route_for(service: &str, model: &str) -> ChatRoute {
    ChatRoute {
        pick: ChatPick::Service {
            service: service.to_string(),
            model: model.to_string(),
        },
        kind: Some("chat".to_string()),
        step: "test".to_string(),
    }
}

fn env_key(name: &str) -> Option<String> {
    match name {
        "DEEPSEEK_API_KEY" => Some("ds-test-key".to_string()),
        "ANTHROPIC_API_KEY" => Some("an-test-key".to_string()),
        _ => None,
    }
}

#[test]
fn stream_failure_after_first_token_does_not_fall_back_and_surfaces_error() {
    let dir = temp_dir("after-token");
    let calls = Arc::new(Mutex::new(Vec::new()));
    let handler: Arc<StreamHandler> = Arc::new(
        |url: &str,
         on_token: &mut dyn FnMut(&str)|
         -> Result<Option<serde_json::Value>, CoreError> {
            on_token("Hello");
            Err(CoreError::Refused(format!("connection reset on {url}")))
        },
    );
    let make_transport = {
        let calls = Arc::clone(&calls);
        let handler = Arc::clone(&handler);
        move || -> Box<dyn ChatTransport> {
            Box::new(ScriptedTransport {
                calls: Arc::clone(&calls),
                handler: Arc::clone(&handler),
            })
        }
    };
    let may_spend = |_: &str| true;
    let ctx = AnswerContext {
        data_dir: &dir,
        qwen_base_url: Some("http://127.0.0.1:8080"),
        qwen_model: Some("qwen3.8-27b"),
        env: &env_key,
        transport: &make_transport,
        may_spend: &may_spend,
    };

    let err = answer_with_fallbacks(
        route_for("deepseek", "deepseek-chat"),
        &[("qwen".to_string(), "qwen3.8-27b".to_string())],
        "hi",
        Some("t-after-1"),
        &ctx,
    )
    .unwrap_err();
    assert!(failed_after_output(&err), "{err}");
    assert_eq!(
        calls.lock().unwrap().len(),
        1,
        "must not call fallback qwen"
    );
    assert!(ThreadStore::new(&dir)
        .turns("t-after-1")
        .unwrap()
        .is_empty());

    calls.lock().unwrap().clear();
    let fb = Fallback {
        route: route_for("qwen", "qwen3.8-27b"),
        reason: "deepseek over budget".to_string(),
        waited: ChatRoute {
            pick: ChatPick::Wait {
                reason: "budget spent".to_string(),
            },
            kind: Some("chat".to_string()),
            step: "wait".to_string(),
        },
    };
    let err = answer_fallback(fb, "hi again", Some("t-after-2"), &ctx).unwrap_err();
    assert!(failed_after_output(&err), "{err}");
    assert_eq!(calls.lock().unwrap().len(), 1);
    assert!(ThreadStore::new(&dir)
        .turns("t-after-2")
        .unwrap()
        .is_empty());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn failure_before_any_token_falls_back_even_if_upstream_echoes_prefix() {
    let dir = temp_dir("before-token");
    let calls = Arc::new(Mutex::new(Vec::new()));
    let handler: Arc<StreamHandler> = Arc::new(
        |url: &str,
         on_token: &mut dyn FnMut(&str)|
         -> Result<Option<serde_json::Value>, CoreError> {
            if url.contains("deepseek") {
                return Err(CoreError::Refused(format!(
                    "{AFTER_OUTPUT_PREFIX}spoofed upstream 503 before output"
                )));
            }
            on_token("Recovered");
            Ok(Some(serde_json::json!({
                "content": [{"type": "text", "text": "Recovered"}],
                "usage": {"input_tokens": 1000, "output_tokens": 200}
            })))
        },
    );
    let make_transport = {
        let calls = Arc::clone(&calls);
        let handler = Arc::clone(&handler);
        move || -> Box<dyn ChatTransport> {
            Box::new(ScriptedTransport {
                calls: Arc::clone(&calls),
                handler: Arc::clone(&handler),
            })
        }
    };
    let may_spend = |_: &str| true;
    let ctx = AnswerContext {
        data_dir: &dir,
        qwen_base_url: Some("http://127.0.0.1:8080"),
        qwen_model: Some("qwen3.8-27b"),
        env: &env_key,
        transport: &make_transport,
        may_spend: &may_spend,
    };

    let reply = answer_with_fallbacks(
        route_for("deepseek", "deepseek-chat"),
        &[("claudeapi".to_string(), "claude-sonnet".to_string())],
        "hi",
        Some("t-before"),
        &ctx,
    )
    .unwrap();
    assert_eq!(calls.lock().unwrap().len(), 2);
    assert_eq!(reply.service.as_deref(), Some("claudeapi"));
    assert_eq!(reply.text.as_deref(), Some("Recovered"));
    assert!(reply.fallback.is_some());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn fallback_from_open_thread_records_move_when_fallback_switches_service() {
    let dir = temp_dir("open-move");
    let fail_deepseek = Arc::new(Mutex::new(false));
    let calls = Arc::new(Mutex::new(Vec::new()));
    let handler: Arc<StreamHandler> = {
        let fail_deepseek = Arc::clone(&fail_deepseek);
        Arc::new(
            move |url: &str,
                  on_token: &mut dyn FnMut(&str)|
                  -> Result<Option<serde_json::Value>, CoreError> {
                if url.contains("deepseek") && *fail_deepseek.lock().unwrap() {
                    return Err(CoreError::Refused("503 before output".to_string()));
                }
                on_token("ok");
                if url.contains("anthropic") {
                    Ok(Some(serde_json::json!({
                        "content": [{"type": "text", "text": "claude fallback reply"}],
                        "usage": {"input_tokens": 500, "output_tokens": 100}
                    })))
                } else {
                    Ok(Some(serde_json::json!({
                        "choices": [{"message": {"content": "summary or deepseek reply"}}],
                        "usage": {"prompt_tokens": 400, "completion_tokens": 80}
                    })))
                }
            },
        )
    };
    let make_transport = {
        let calls = Arc::clone(&calls);
        let handler = Arc::clone(&handler);
        move || -> Box<dyn ChatTransport> {
            Box::new(ScriptedTransport {
                calls: Arc::clone(&calls),
                handler: Arc::clone(&handler),
            })
        }
    };
    let may_spend = |_: &str| true;
    let ctx = AnswerContext {
        data_dir: &dir,
        qwen_base_url: Some("http://127.0.0.1:8080"),
        qwen_model: Some("qwen3.8-27b"),
        env: &env_key,
        transport: &make_transport,
        may_spend: &may_spend,
    };

    answer_route(
        route_for("deepseek", "deepseek-chat"),
        "turn 1",
        Some("t-move"),
        &ctx,
    )
    .unwrap();
    *fail_deepseek.lock().unwrap() = true;

    let reply = answer_with_fallbacks(
        route_for("deepseek", "deepseek-chat"),
        &[("claudeapi".to_string(), "claude-sonnet".to_string())],
        "turn 2",
        Some("t-move"),
        &ctx,
    )
    .unwrap();
    assert_eq!(reply.service.as_deref(), Some("claudeapi"));
    assert_eq!(reply.moved_from.as_deref(), Some("deepseek deepseek-chat"));
    let rows = ThreadStore::new(&dir).read("t-move").unwrap();
    assert!(rows.iter().any(|r| r.role.as_deref() == Some(MOVE_ROLE)));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn every_answered_turn_logs_tokens_in_tokens_out_and_dollars() {
    let dir = temp_dir("log-costs");
    let calls = Arc::new(Mutex::new(Vec::new()));
    let handler: Arc<StreamHandler> = Arc::new(
        |url: &str,
         on_token: &mut dyn FnMut(&str)|
         -> Result<Option<serde_json::Value>, CoreError> {
            on_token("ok");
            if url.contains("anthropic") {
                Ok(Some(serde_json::json!({
                    "content": [{"type": "text", "text": "from claudeapi"}],
                    "usage": {"input_tokens": 1000, "output_tokens": 500}
                })))
            } else if url.contains("deepseek") {
                Ok(Some(serde_json::json!({
                    "choices": [{"message": {"content": "from deepseek"}}],
                    "usage": {"prompt_tokens": 2000, "completion_tokens": 400}
                })))
            } else {
                Ok(Some(serde_json::json!({
                    "choices": [{"message": {"content": "from qwen"}}],
                    "usage": {"prompt_tokens": 300, "completion_tokens": 100}
                })))
            }
        },
    );
    let make_transport = {
        let calls = Arc::clone(&calls);
        let handler = Arc::clone(&handler);
        move || -> Box<dyn ChatTransport> {
            Box::new(ScriptedTransport {
                calls: Arc::clone(&calls),
                handler: Arc::clone(&handler),
            })
        }
    };
    let may_spend = |_: &str| true;
    let ctx = AnswerContext {
        data_dir: &dir,
        qwen_base_url: Some("http://127.0.0.1:8080"),
        qwen_model: Some("qwen3.8-27b"),
        env: &env_key,
        transport: &make_transport,
        may_spend: &may_spend,
    };

    answer_route(
        route_for("deepseek", "deepseek-chat"),
        "q1",
        Some("t-ds"),
        &ctx,
    )
    .unwrap();
    answer_route(
        route_for("claudeapi", "claude-sonnet"),
        "q2",
        Some("t-an"),
        &ctx,
    )
    .unwrap();
    answer_route(route_for("qwen", "qwen3.8-27b"), "q3", Some("t-qw"), &ctx).unwrap();

    let store = ThreadStore::new(&dir);
    let ds = store.turns("t-ds").unwrap().pop().unwrap();
    assert_eq!(
        (ds.tokens_in, ds.tokens_out, ds.tokens),
        (Some(2000), Some(400), Some(2400))
    );
    assert!(ds.cost_usd.unwrap() > 0.0);

    let an = store.turns("t-an").unwrap().pop().unwrap();
    assert_eq!(
        (an.tokens_in, an.tokens_out, an.tokens),
        (Some(1000), Some(500), Some(1500))
    );
    assert!(an.cost_usd.unwrap() > 0.0);

    let qw = store.turns("t-qw").unwrap().pop().unwrap();
    assert_eq!(
        (qw.tokens_in, qw.tokens_out, qw.tokens),
        (Some(300), Some(100), Some(400))
    );
    assert_eq!(qw.cost_usd, Some(0.0));

    let _ = std::fs::remove_dir_all(&dir);
}
