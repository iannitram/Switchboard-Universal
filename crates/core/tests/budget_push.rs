//! Locked tests for #562 (BUD-4: the 30-minute push carries Claude's reading and estimate too).

use std::path::{Path, PathBuf};
use switchboard_core::budget::{with_claude, BudgetSnapshot, ClaudePool, PoolRow};

/// 2026-11-08 2:00pm UTC: the reading was taken 65 minutes before `NOW`.
const NOW: i64 = 1_794_146_400 + 65 * 60;

const LOG_ONE: &str = r#"{"type":"assistant","timestamp":"2026-11-08T14:00:00Z","requestId":"req_1","message":{"id":"msg_1","usage":{"input_tokens":100,"output_tokens":200,"cache_creation_input_tokens":300,"cache_read_input_tokens":5000}}}
{"type":"assistant","timestamp":"2026-11-08T13:59:59Z","requestId":"req_0","message":{"id":"msg_0","usage":{"input_tokens":1000,"output_tokens":1000}}}
{"type":"assistant","timestamp":"2026-11-08T14:00:00Z","requestId":"req_1","message":{"id":"msg_1","usage":{"input_tokens":100,"output_tokens":200,"cache_creation_input_tokens":300}}}
{"type":"user","timestamp":"2026-11-08T14:10:00Z","message":{"role":"user","content":"hi"}}
garbage
{"type":"assistant","timestamp":"yesterday","message":{"id":"msg_9","usage":{"input_tokens":7,"output_tokens":7}}}
"#;

const LOG_TWO: &str = r#"{"type":"assistant","timestamp":"2026-11-08T15:05:30.250Z","requestId":"req_2","message":{"id":"msg_2","usage":{"input_tokens":10,"output_tokens":20}}}
{"type":"assistant","timestamp":"2026-11-08T15:06:00Z","message":{"usage":{"input_tokens":1,"output_tokens":2}}}
"#;

fn projects_dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sb-bud4-push-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    let project = d.join("projects").join("one");
    std::fs::create_dir_all(&project).unwrap();
    write(&project.join("one.jsonl"), LOG_ONE);
    write(&project.join("two.jsonl"), LOG_TWO);
    d.join("projects")
}

fn write(path: &Path, text: &str) {
    std::fs::write(path, text).unwrap();
}

fn row(pool: &str, pct: Option<f64>, age: Option<i64>) -> PoolRow {
    PoolRow {
        pool: pool.into(),
        pct,
        pace: Some(3.0),
        delta: Some(-1.0),
        verdict: "on-pace".into(),
        reading_age_min: age,
        stale: false,
        why: String::new(),
    }
}

#[test]
fn with_claude_pairs_the_rows_with_the_reading_and_the_estimate() {
    let rows = vec![
        row("codex", Some(40.0), None),
        row("claude", Some(2.0), Some(65)),
    ];
    let projects = projects_dir("pairs");
    let snapshot = with_claude(rows.clone(), NOW, &[projects]).unwrap();
    assert_eq!(snapshot.rows, rows, "the pool rows come back unchanged");
    assert_eq!(
        snapshot.claude,
        Some(ClaudePool {
            reading_pct: Some(2.0),
            reading_age_min: Some(65),
            estimate_tokens_since: 633,
            estimate_messages: 3,
        })
    );
}

#[test]
fn with_claude_over_rows_with_no_claude_pool_has_no_claude() {
    let rows = vec![row("codex", Some(40.0), None)];
    let snapshot = with_claude(rows.clone(), NOW, &[]).unwrap();
    assert_eq!(snapshot, BudgetSnapshot { rows, claude: None });
}

#[test]
fn the_push_is_an_object_with_rows_and_claude_never_a_bare_list() {
    let rows = vec![row("claude", Some(2.0), Some(65))];
    let snapshot = with_claude(rows, NOW, &[]).unwrap();
    let json = serde_json::to_value(&snapshot).unwrap();
    assert!(json.is_object(), "{json}");
    assert!(json.get("rows").is_some_and(|r| r.is_array()), "{json}");
    assert!(json.get("claude").is_some(), "{json}");
}
