use switchboard_core::workloop::{
    cap_command_output_tail, cap_file_read, cap_head_utf8, cap_tail_utf8, cap_tool_result,
    effective_context_budget, parse_overflow_limit_tokens, trim_transcript_to_budget,
    TranscriptEntry, TranscriptKind, DEFAULT_CLOUD_BUDGET_TOKENS, DEFAULT_LOCAL_BUDGET_TOKENS,
    KEEP_RECENT_MESSAGES, MAX_COMMAND_TAIL_BYTES, MAX_FILE_READ_BYTES, MAX_TOOL_RESULT_BYTES,
    OLD_TOOL_RESULT_MAX_CHARS,
};
use switchboard_core::CoreError;

#[test]
fn cap_head_utf8_respects_multibyte_boundaries() {
    let sample = "alpha🚀beta日本語gamma";
    let capped = cap_head_utf8(sample, 7);
    // "alpha" is 5 bytes, "🚀" is 4 bytes (total 9 bytes), so 7 must stop at "alpha".
    assert_eq!(capped, "alpha");
    assert!(capped.len() <= 7);

    let capped_cjk = cap_head_utf8("日本語テスト", 5);
    // Each CJK char is 3 bytes.
    assert_eq!(capped_cjk, "日");
    assert_eq!(capped_cjk.len(), 3);
}

#[test]
fn cap_tail_utf8_respects_multibyte_boundaries() {
    let sample = "prefix🚀日本語end";
    // "end" = 3 bytes, "語" = 3 bytes -> 5 bytes from tail must keep "end" only.
    let capped = cap_tail_utf8(sample, 5);
    assert_eq!(capped, "end");
    assert!(capped.len() <= 5);

    let capped_exact = cap_tail_utf8(sample, 6);
    assert_eq!(capped_exact, "語end");
}

#[test]
fn specialized_cappers_enforce_spec_byte_limits() {
    let big_tool = "x".repeat(MAX_TOOL_RESULT_BYTES + 500);
    assert_eq!(cap_tool_result(&big_tool).len(), MAX_TOOL_RESULT_BYTES);

    let big_file = "y".repeat(MAX_FILE_READ_BYTES + 1024);
    assert_eq!(cap_file_read(&big_file).len(), MAX_FILE_READ_BYTES);

    let mut big_cmd = "a".repeat(MAX_COMMAND_TAIL_BYTES);
    big_cmd.push_str("TAIL_MARKER");
    let tail = cap_command_output_tail(&big_cmd);
    assert_eq!(tail.len(), MAX_COMMAND_TAIL_BYTES);
    assert!(tail.ends_with("TAIL_MARKER"));
}

#[test]
fn parse_overflow_limit_distinguishes_request_vs_limit_tokens() {
    let llama = "request (41000 tokens) exceeds the available context size (32768 tokens)";
    assert_eq!(parse_overflow_limit_tokens(llama), Some(32_768));

    let openai =
        "This model's maximum context length is 128000 tokens. However, you requested 130000 tokens.";
    assert_eq!(parse_overflow_limit_tokens(openai), Some(128_000));

    let anthropic = "context_length_exceeded: limit 16384 tokens reached";
    assert_eq!(parse_overflow_limit_tokens(anthropic), Some(16_384));
}

#[test]
fn parse_overflow_limit_rejects_zero_and_tiny_values() {
    assert_eq!(
        parse_overflow_limit_tokens("maximum context length is 0 tokens"),
        None
    );
    assert_eq!(parse_overflow_limit_tokens("context limit: 128"), None);
    assert_eq!(parse_overflow_limit_tokens("unrelated timeout error"), None);
}

#[test]
fn effective_context_budget_follows_precedence_rules() {
    assert_eq!(
        effective_context_budget(Some(10_000), Some(32_768), true).unwrap(),
        10_000
    );
    // Reported minus a quarter: 32768 - 8192 = 24576.
    assert_eq!(
        effective_context_budget(None, Some(32_768), true).unwrap(),
        24_576
    );
    assert_eq!(
        effective_context_budget(None, None, true).unwrap(),
        DEFAULT_LOCAL_BUDGET_TOKENS
    );
    assert_eq!(
        effective_context_budget(None, None, false).unwrap(),
        DEFAULT_CLOUD_BUDGET_TOKENS
    );
    assert!(matches!(
        effective_context_budget(Some(0), None, true),
        Err(CoreError::Refused(_))
    ));
    assert!(matches!(
        effective_context_budget(None, Some(0), false),
        Err(CoreError::Refused(_))
    ));
}

#[test]
fn trim_transcript_preserves_last_12_and_trims_older_entries() {
    let mut entries = Vec::new();
    // 3 older entries (will be trimmed)
    entries.push(TranscriptEntry {
        kind: TranscriptKind::Assistant,
        content: "old reply".to_string(),
        thinking: Some("secret chain of thought".to_string()),
    });
    entries.push(TranscriptEntry {
        kind: TranscriptKind::ToolResult,
        content: "🚀".repeat(OLD_TOOL_RESULT_MAX_CHARS + 50),
        thinking: None,
    });
    entries.push(TranscriptEntry {
        kind: TranscriptKind::User,
        content: "follow up".to_string(),
        thinking: None,
    });

    // 12 recent entries (must remain verbatim)
    for idx in 0..KEEP_RECENT_MESSAGES {
        entries.push(TranscriptEntry {
            kind: TranscriptKind::ToolResult,
            content: "z".repeat(OLD_TOOL_RESULT_MAX_CHARS + 100 + idx),
            thinking: Some(format!("keep thinking {idx}")),
        });
    }

    let result = trim_transcript_to_budget(&entries, 100_000).expect("trim ok");
    assert_eq!(result.dropped_thinking_count, 1);
    assert_eq!(result.shortened_tool_results, 1);
    assert!(result.entries[0].thinking.is_none());
    assert_eq!(
        result.entries[1].content.chars().count(),
        OLD_TOOL_RESULT_MAX_CHARS
    );
    assert_eq!(result.entries[2].content, "follow up");
    // Recent 12 entries preserved untouched.
    for (offset, entry) in result.entries[3..].iter().enumerate() {
        assert_eq!(
            entry.thinking.as_deref(),
            Some(format!("keep thinking {offset}").as_str())
        );
        assert_eq!(
            entry.content.chars().count(),
            OLD_TOOL_RESULT_MAX_CHARS + 100 + offset
        );
    }
    assert!(!result.needs_oldest_two_thirds_summary);
}

#[test]
fn trim_transcript_triggers_summary_above_75_percent_budget_and_refuses_zero_budget() {
    assert!(matches!(
        trim_transcript_to_budget(&[], 0),
        Err(CoreError::Refused(_))
    ));

    let entries: Vec<TranscriptEntry> = (0..9)
        .map(|i| TranscriptEntry {
            kind: TranscriptKind::User,
            content: format!("msg {i} ") + &"a".repeat(200),
            thinking: None,
        })
        .collect();

    // ~1854 chars -> ~464 tokens. Budget 600 -> 75% is 450, so summary should trigger.
    let trimmed = trim_transcript_to_budget(&entries, 600).expect("trim ok");
    assert!(trimmed.estimated_tokens > 450);
    assert!(trimmed.needs_oldest_two_thirds_summary);
    assert_eq!(trimmed.summary_split_index, 6);
}

#[test]
fn carbon_parse_overflow_limit_rejects_non_context_and_prose_numbers() {
    assert_eq!(
        parse_overflow_limit_tokens("rate limit exceeded; retry after 500 ms"),
        None
    );
    assert_eq!(
        parse_overflow_limit_tokens("rate limit: 1000 requests per minute"),
        None
    );
    assert_eq!(
        parse_overflow_limit_tokens("context limit is unknown for request (41000 tokens)"),
        None
    );
    assert_eq!(
        parse_overflow_limit_tokens("llama.cpp overflow: n_ctx = 32,768"),
        Some(32_768)
    );
}
