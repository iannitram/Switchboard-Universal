//! Pure-Rust UTF-8-safe tool-output cappers, overflow limit parser, and
//! single-refit transcript trimmer (`docs/work-loop.md` §3).

use serde::{Deserialize, Serialize};

use crate::workloop::packet::CHARS_PER_TOKEN;
use crate::CoreError;

/// Number of most-recent transcript messages preserved verbatim.
pub const KEEP_RECENT_MESSAGES: usize = 12;

/// Maximum character count kept for tool results older than [`KEEP_RECENT_MESSAGES`].
pub const OLD_TOOL_RESULT_MAX_CHARS: usize = 400;

/// Maximum byte size retained for a single tool result (16 KiB).
pub const MAX_TOOL_RESULT_BYTES: usize = 16 * 1024;

/// Maximum byte size retained for a single file read (256 KiB).
pub const MAX_FILE_READ_BYTES: usize = 256 * 1024;

/// Maximum trailing byte size retained for command output (24 KiB).
pub const MAX_COMMAND_TAIL_BYTES: usize = 24 * 1024;

/// Default token budget for a local model when neither configured nor reported.
pub const DEFAULT_LOCAL_BUDGET_TOKENS: usize = 24_000;

/// Default token budget for a cloud model when neither configured nor reported.
pub const DEFAULT_CLOUD_BUDGET_TOKENS: usize = 150_000;

/// Minimum plausible context window accepted from an overflow error message.
const MIN_REPORTED_CONTEXT_TOKENS: usize = 256;

/// Truncates `input` to at most `max_bytes`, keeping its prefix on a valid
/// UTF-8 character boundary.
#[must_use]
pub fn cap_head_utf8(input: &str, max_bytes: usize) -> String {
    if input.len() <= max_bytes {
        return input.to_string();
    }
    let mut end = max_bytes;
    while end > 0 && !input.is_char_boundary(end) {
        end -= 1;
    }
    input[..end].to_string()
}

/// Truncates `input` to at most `max_bytes`, keeping its trailing bytes on a
/// valid UTF-8 character boundary.
#[must_use]
pub fn cap_tail_utf8(input: &str, max_bytes: usize) -> String {
    if input.len() <= max_bytes {
        return input.to_string();
    }
    let mut start = input.len() - max_bytes;
    while start < input.len() && !input.is_char_boundary(start) {
        start += 1;
    }
    input[start..].to_string()
}

/// Caps a tool result at [`MAX_TOOL_RESULT_BYTES`] on a UTF-8 boundary.
#[must_use]
pub fn cap_tool_result(input: &str) -> String {
    cap_head_utf8(input, MAX_TOOL_RESULT_BYTES)
}

/// Caps a file read at [`MAX_FILE_READ_BYTES`] on a UTF-8 boundary.
#[must_use]
pub fn cap_file_read(input: &str) -> String {
    cap_head_utf8(input, MAX_FILE_READ_BYTES)
}

/// Caps command output at its last [`MAX_COMMAND_TAIL_BYTES`] on a UTF-8 boundary.
#[must_use]
pub fn cap_command_output_tail(input: &str) -> String {
    cap_tail_utf8(input, MAX_COMMAND_TAIL_BYTES)
}

/// Parses a reported context window limit from common LLM / llama.cpp overflow
/// error messages.
///
/// Prefers the stated **limit** rather than the oversized request token count
/// (for example, in `"request (41000 tokens) exceeds the available context size
/// (32768 tokens)"`, returns `Some(32768)`). Refuses `0` and values below
/// [`MIN_REPORTED_CONTEXT_TOKENS`].
#[must_use]
pub fn parse_overflow_limit_tokens(error_text: &str) -> Option<usize> {
    let lower = error_text.to_ascii_lowercase();
    const CONTEXT_MARKERS: &[&str] = &[
        "maximum context length is",
        "available context size",
        "context_length_exceeded: limit",
        "context window limit",
        "context limit is",
        "context limit:",
        "max context length",
        "n_ctx =",
        "n_ctx=",
        "n_ctx:",
    ];
    const GENERIC_LIMIT_MARKERS: &[&str] = &["limit is", "limit:", "limit "];

    for marker in CONTEXT_MARKERS {
        if let Some(pos) = lower.find(marker) {
            let after = &lower[pos + marker.len()..];
            if let Some(tokens) = leading_context_usize(after) {
                if tokens >= MIN_REPORTED_CONTEXT_TOKENS {
                    return Some(tokens);
                }
            }
        }
    }

    if lower.contains("context") || lower.contains("token") || lower.contains("n_ctx") {
        for marker in GENERIC_LIMIT_MARKERS {
            if let Some(pos) = lower.find(marker) {
                let after = &lower[pos + marker.len()..];
                if let Some(tokens) = leading_context_usize(after) {
                    if tokens >= MIN_REPORTED_CONTEXT_TOKENS {
                        return Some(tokens);
                    }
                }
            }
        }
    }

    None
}

fn leading_context_usize(text: &str) -> Option<usize> {
    let trimmed = text.trim_start_matches(|c: char| {
        c.is_ascii_whitespace() || matches!(c, '(' | '[' | ':' | '=')
    });
    let mut digits = String::new();
    let mut consumed = 0usize;
    for ch in trimmed.chars() {
        if ch.is_ascii_digit() {
            digits.push(ch);
            consumed += ch.len_utf8();
        } else if ch == ',' && !digits.is_empty() {
            consumed += ch.len_utf8();
        } else {
            break;
        }
    }
    if digits.is_empty() {
        return None;
    }
    let rest = trimmed[consumed..].trim_start();
    let unit: String = rest
        .chars()
        .take_while(|c| c.is_ascii_alphabetic())
        .collect();
    if matches!(
        unit.as_str(),
        "ms" | "s"
            | "sec"
            | "secs"
            | "second"
            | "seconds"
            | "min"
            | "mins"
            | "mb"
            | "gb"
            | "kb"
            | "b"
            | "bytes"
            | "req"
            | "reqs"
            | "requests"
    ) {
        return None;
    }
    digits.parse::<usize>().ok()
}

/// Computes the effective context token budget (`docs/work-loop.md` §3):
/// the configured size, else the server-reported window minus a quarter, else
/// [`DEFAULT_LOCAL_BUDGET_TOKENS`] for a local model or
/// [`DEFAULT_CLOUD_BUDGET_TOKENS`] for a cloud model.
///
/// # Errors
/// Returns [`CoreError::Refused`] when `configured_tokens` or
/// `server_reported_tokens` is `Some(0)`.
pub fn effective_context_budget(
    configured_tokens: Option<usize>,
    server_reported_tokens: Option<usize>,
    is_local_model: bool,
) -> Result<usize, CoreError> {
    if let Some(configured) = configured_tokens {
        if configured == 0 {
            return Err(CoreError::Refused(
                "configured context budget must be greater than zero".to_string(),
            ));
        }
        return Ok(configured);
    }

    if let Some(reported) = server_reported_tokens {
        if reported == 0 {
            return Err(CoreError::Refused(
                "server-reported context window must be greater than zero".to_string(),
            ));
        }
        let minus_quarter = reported - (reported / 4);
        return Ok(minus_quarter.max(1));
    }

    if is_local_model {
        Ok(DEFAULT_LOCAL_BUDGET_TOKENS)
    } else {
        Ok(DEFAULT_CLOUD_BUDGET_TOKENS)
    }
}

/// Role/kind of a transcript entry in the in-process build loop.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TranscriptKind {
    User,
    Assistant,
    ToolResult,
    System,
}

/// One message in an in-process agent transcript.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TranscriptEntry {
    pub kind: TranscriptKind,
    pub content: String,
    pub thinking: Option<String>,
}

/// Result of trimming a transcript to fit a token budget.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrimmedTranscript {
    pub entries: Vec<TranscriptEntry>,
    pub estimated_tokens: usize,
    pub dropped_thinking_count: usize,
    pub shortened_tool_results: usize,
    pub needs_oldest_two_thirds_summary: bool,
    pub summary_split_index: usize,
}

/// Trims older transcript entries while keeping the last [`KEEP_RECENT_MESSAGES`]
/// verbatim (`docs/work-loop.md` §3).
///
/// For messages older than the last 12:
/// - Drops `thinking` (setting it to `None` and incrementing `dropped_thinking_count`).
/// - Shortens `TranscriptKind::ToolResult` content over [`OLD_TOOL_RESULT_MAX_CHARS`]
///   Unicode scalar values down to [`OLD_TOOL_RESULT_MAX_CHARS`] chars.
///
/// Estimates tokens using `chars.div_ceil(CHARS_PER_TOKEN)` and sets
/// `needs_oldest_two_thirds_summary` when estimated tokens exceed 75% of
/// `budget_tokens`.
///
/// # Errors
/// Returns [`CoreError::Refused`] when `budget_tokens == 0`.
pub fn trim_transcript_to_budget(
    entries: &[TranscriptEntry],
    budget_tokens: usize,
) -> Result<TrimmedTranscript, CoreError> {
    if budget_tokens == 0 {
        return Err(CoreError::Refused(
            "transcript budget_tokens must be greater than zero".to_string(),
        ));
    }

    let keep_start = entries.len().saturating_sub(KEEP_RECENT_MESSAGES);
    let mut trimmed = Vec::with_capacity(entries.len());
    let mut dropped_thinking_count = 0usize;
    let mut shortened_tool_results = 0usize;
    let mut total_chars = 0usize;

    for (idx, entry) in entries.iter().enumerate() {
        let mut next = entry.clone();
        if idx < keep_start {
            if next.thinking.is_some() {
                next.thinking = None;
                dropped_thinking_count += 1;
            }
            if next.kind == TranscriptKind::ToolResult
                && next.content.chars().count() > OLD_TOOL_RESULT_MAX_CHARS
            {
                next.content = next
                    .content
                    .chars()
                    .take(OLD_TOOL_RESULT_MAX_CHARS)
                    .collect();
                shortened_tool_results += 1;
            }
        }
        total_chars = total_chars.saturating_add(next.content.chars().count());
        if let Some(thinking) = &next.thinking {
            total_chars = total_chars.saturating_add(thinking.chars().count());
        }
        trimmed.push(next);
    }

    let estimated_tokens = total_chars.div_ceil(CHARS_PER_TOKEN);
    let three_quarters = budget_tokens.saturating_mul(3) / 4;
    let needs_oldest_two_thirds_summary = estimated_tokens > three_quarters;
    let summary_split_index = (entries.len().saturating_mul(2)) / 3;

    Ok(TrimmedTranscript {
        entries: trimmed,
        estimated_tokens,
        dropped_thinking_count,
        shortened_tool_results,
        needs_oldest_two_thirds_summary,
        summary_split_index,
    })
}
