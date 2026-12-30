#[path = "../src/mcp.rs"]
#[allow(dead_code)]
mod mcp;

use std::io::Cursor;

use mcp::{serve_outside_job_worktree, ReadCore, WriteCore, CLAUDE_CODE_REPLY_BUDGET_BYTES};
use serde_json::{json, Value};
use switchboard_core::budget::PoolEdit;
use switchboard_core::error::{CoreError, ErrorBody};
use switchboard_core::guarded::GuardedWrites;
use switchboard_core::read::Warning;
use switchboard_core::waiting::Item;

struct LargeReportsCore {
    payload: Value,
    warnings: Vec<Warning>,
}

impl ReadCore for LargeReportsCore {
    fn call(&self, _tool: &str, _args: &Value) -> Result<Value, ErrorBody> {
        Ok(self.payload.clone())
    }

    fn call_with_notes(
        &self,
        _tool: &str,
        _args: &Value,
    ) -> Result<(Value, Vec<Warning>, Option<Value>), ErrorBody> {
        Ok((self.payload.clone(), self.warnings.clone(), None))
    }
}

struct NoWrites;

impl GuardedWrites for NoWrites {
    fn merge(&self, _: &str, _: u64) -> Result<(), CoreError> {
        unreachable!()
    }
    fn file(&self, _: Item) -> Result<(), CoreError> {
        unreachable!()
    }
    fn full_repo(&self, _: &str) -> Result<Option<String>, CoreError> {
        unreachable!()
    }
}

impl WriteCore for NoWrites {
    fn pool_edit(&self, _: &str, _: &PoolEdit) -> Result<String, String> {
        unreachable!()
    }
    fn budget_refresh(&self) -> Result<Value, String> {
        unreachable!()
    }
}

fn run_lines(core: &dyn ReadCore, requests: &[Value]) -> Vec<String> {
    let mut input = String::new();
    for req in requests {
        input.push_str(&req.to_string());
        input.push('\n');
    }
    let mut out = Vec::new();
    serve_outside_job_worktree(
        Cursor::new(input.into_bytes()),
        &mut out,
        core,
        None,
        &NoWrites,
    )
    .expect("serve");
    String::from_utf8(out)
        .expect("utf8 output")
        .lines()
        .map(str::to_string)
        .collect()
}

fn big_reports_payload() -> Value {
    let rows: Vec<Value> = (0..450)
        .map(|i| {
            json!({
                "id": format!("job-{i:04}"),
                "title": format!("Report {i} — unicode check café 🚀 \"quoted\" line\nsecond line"),
                "outcome": "succeeded",
                "detail": "x".repeat(220),
            })
        })
        .collect();
    Value::Array(rows)
}

#[test]
fn claude_code_caps_large_reports_reply_under_80kb_and_pages_full_answer() {
    let payload = big_reports_payload();
    let expected_full = payload.to_string();
    assert!(
        expected_full.len() > CLAUDE_CODE_REPLY_BUDGET_BYTES,
        "fixture must exceed 80 KiB, got {}",
        expected_full.len()
    );

    let core = LargeReportsCore {
        payload,
        warnings: Vec::new(),
    };
    let init = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": "2024-11-05",
            "capabilities": {},
            "clientInfo": { "name": "claude-code", "version": "1.0.0" }
        }
    });
    let call_reports = json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "tools/call",
        "params": { "name": "reports", "arguments": {} }
    });

    let first_pass = run_lines(&core, &[init.clone(), call_reports.clone()]);
    assert_eq!(first_pass.len(), 2);
    assert!(
        first_pass[1].len() < CLAUDE_CODE_REPLY_BUDGET_BYTES,
        "capped reply line must be < 80 KiB, got {}",
        first_pass[1].len()
    );

    let capped: Value = serde_json::from_str(&first_pass[1]).unwrap();
    assert_eq!(capped["result"]["isError"], false);
    let summary_text = capped["result"]["content"][0]["text"].as_str().unwrap();
    let summary: Value = serde_json::from_str(summary_text).unwrap();
    assert_eq!(summary["truncated"], true);
    let page_count = summary["page_count"].as_u64().unwrap() as usize;
    assert!(
        page_count >= 2,
        "expected at least 2 pages, got {page_count}"
    );
    let first_uri = summary["resource_uri"].as_str().unwrap();
    assert!(first_uri.starts_with("switchboard://reply/"), "{first_uri}");
    let base_uri = first_uri.split_once("?page=").unwrap().0;

    let mut session_reqs = vec![
        init,
        call_reports,
        json!({ "jsonrpc": "2.0", "id": 3, "method": "resources/list", "params": {} }),
    ];
    for p in 1..=page_count {
        session_reqs.push(json!({
            "jsonrpc": "2.0",
            "id": 100 + p,
            "method": "resources/read",
            "params": { "uri": format!("{base_uri}?page={p}") }
        }));
    }

    let lines = run_lines(&core, &session_reqs);
    assert_eq!(lines.len(), 3 + page_count);
    let listed: Value = serde_json::from_str(&lines[2]).unwrap();
    assert_eq!(
        listed["result"]["resources"].as_array().unwrap().len(),
        page_count
    );

    let mut reconstructed = String::new();
    for line in &lines[3..] {
        assert!(
            line.len() < CLAUDE_CODE_REPLY_BUDGET_BYTES,
            "each page JSON-RPC line must be < 80 KiB, got {}",
            line.len()
        );
        let page_reply: Value = serde_json::from_str(line).unwrap();
        let chunk = page_reply["result"]["contents"][0]["text"]
            .as_str()
            .expect("page text");
        reconstructed.push_str(chunk);
    }
    assert_eq!(reconstructed, expected_full);
}

#[test]
fn claude_code_caps_multi_block_reply_when_warnings_push_line_over_80kb() {
    let core = LargeReportsCore {
        payload: json!([{"id": "small"}]),
        warnings: vec![Warning {
            file: "big.json".to_string(),
            reason: "w".repeat(90 * 1024),
        }],
    };
    let lines = run_lines(
        &core,
        &[
            json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "initialize",
                "params": { "clientInfo": { "name": "claude-code" } }
            }),
            json!({
                "jsonrpc": "2.0",
                "id": 2,
                "method": "tools/call",
                "params": { "name": "reports", "arguments": {} }
            }),
        ],
    );
    assert!(
        lines[1].len() < CLAUDE_CODE_REPLY_BUDGET_BYTES,
        "multi-block reply must be capped < 80 KiB, got {}",
        lines[1].len()
    );
}

#[test]
fn other_client_name_gets_full_uncapped_reply_over_80kb() {
    let payload = big_reports_payload();
    let expected_full = payload.to_string();
    let core = LargeReportsCore {
        payload,
        warnings: Vec::new(),
    };
    let lines = run_lines(
        &core,
        &[
            json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "initialize",
                "params": {
                    "protocolVersion": "2024-11-05",
                    "capabilities": {},
                    "clientInfo": { "name": "cursor", "version": "1.0.0" }
                }
            }),
            json!({
                "jsonrpc": "2.0",
                "id": 2,
                "method": "tools/call",
                "params": { "name": "reports", "arguments": {} }
            }),
        ],
    );
    assert!(lines[1].len() > CLAUDE_CODE_REPLY_BUDGET_BYTES);
    let reply: Value = serde_json::from_str(&lines[1]).unwrap();
    assert_eq!(
        reply["result"]["content"][0]["text"].as_str().unwrap(),
        expected_full
    );
}
