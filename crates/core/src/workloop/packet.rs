//! Fresh-context catch-up packet builder (`docs/work-loop.md` §6 "The catch-up packet").
//!
//! Shares normalisation and missing-anchor checks with `crate::frontdoor::packet`. Every turn
//! receives the same six-section prompt shape sized to a share of the probed model window.
//! Section 1 (the star brief) is never trimmed; if it does not fit, the caller receives
//! `PacketError::BriefExceedsBudget` so the star is split rather than truncated.

use crate::frontdoor::packet::{missing_from_summary, normalised};

use super::handoff::HandoffRecord;
use super::judge::{tail_utf8, CheckValue, RoundJudgment};
use super::StarSpec;

/// Conservative character-to-token ratio (`docs/work-loop.md` §3).
pub const CHARS_PER_TOKEN: usize = 4;
/// Default share numerator (half the probed model window).
pub const DEFAULT_WINDOW_SHARE_NUM: usize = 1;
/// Default share denominator (half the probed model window).
pub const DEFAULT_WINDOW_SHARE_DEN: usize = 2;

/// Errors returned when building a catch-up packet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PacketError {
    BriefExceedsBudget {
        brief_bytes: usize,
        budget_bytes: usize,
    },
    ZeroWindow,
}

impl std::fmt::Display for PacketError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::BriefExceedsBudget {
                brief_bytes,
                budget_bytes,
            } => write!(
                f,
                "star brief ({brief_bytes} bytes) exceeds packet budget ({budget_bytes} bytes)"
            ),
            Self::ZeroWindow => write!(f, "model window is zero tokens"),
        }
    }
}

impl std::error::Error for PacketError {}

/// Extract unfenced lines from `docs/code-map.md` whose backticked path matches any prefix.
pub fn extract_code_map_snippet(code_map_md: &str, prefixes: &[String]) -> String {
    if prefixes.is_empty() {
        return String::new();
    }
    let norm_prefixes: Vec<String> = prefixes
        .iter()
        .map(|p| p.replace('\\', "/").trim_start_matches("./").to_string())
        .filter(|p| !p.is_empty())
        .collect();
    if norm_prefixes.is_empty() {
        return String::new();
    }

    let mut in_fence = false;
    let mut matched = Vec::new();
    for line in code_map_md.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }
        if line_has_matching_backtick_path(line, &norm_prefixes) {
            matched.push(line);
        }
    }
    matched.join("\n")
}

fn line_has_matching_backtick_path(line: &str, prefixes: &[String]) -> bool {
    let mut rest = line;
    while let Some(open) = rest.find('`') {
        let after_open = &rest[open + 1..];
        let Some(close) = after_open.find('`') else {
            break;
        };
        let token = after_open[..close].replace('\\', "/");
        let token = token.trim_start_matches("./");
        if prefixes.iter().any(|p| token.starts_with(p.as_str())) {
            return true;
        }
        rest = &after_open[close + 1..];
    }
    false
}

/// Inputs for building one fresh-context catch-up packet.
pub struct PacketInputs<'a> {
    pub star: &'a StarSpec,
    pub code_map_snippet: &'a str,
    pub round: u32,
    pub tries_left: u32,
    pub last_judgment: Option<&'a RoundJudgment>,
    pub last_handoff: Option<&'a HandoffRecord>,
    pub open_unknowns: &'a [String],
    pub owner_notes: &'a [String],
    pub window_tokens: usize,
    pub budget_share_pct: u8,
}

/// Assembled catch-up packet ready to send to the builder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatchUpPacket {
    pub prompt: String,
    pub budget_bytes: usize,
    pub used_bytes: usize,
    pub trimmed_failing_output: bool,
    pub missing_anchors: Vec<String>,
}

fn format_section_1(star: &StarSpec) -> String {
    let mut lines = Vec::new();
    lines.push(format!("Star: {} — {}", star.star_id(), star.title));
    lines.push(format!("Size: {}", star.size));
    lines.push(star.brief.trim().to_string());
    if !star.files_allowed.is_empty() {
        lines.push(format!("Files allowed: {}", star.files_allowed.join(", ")));
    }
    if !star.locked_test_files.is_empty() {
        lines.push(format!(
            "Locked test files (do not edit): {}",
            star.locked_test_files.join(", ")
        ));
    }
    if !star.checks.is_empty() {
        let names: Vec<&str> = star.checks.iter().map(|c| c.name.as_str()).collect();
        lines.push(format!("Locked checks: {}", names.join(", ")));
    }
    lines.join("\n")
}

fn format_section_3(round: u32, tries_left: u32, judgment: Option<&RoundJudgment>) -> String {
    if round == 0 {
        return String::new();
    }
    let Some(judgment) = judgment else {
        return String::new();
    };
    let mut lines = Vec::new();
    lines.push(format!(
        "Round: {round} | Tries left on current model: {tries_left}"
    ));
    for c in &judgment.checks {
        lines.push(format!(
            "- {}: {} (exit {}) — {}",
            c.name,
            c.status.as_str(),
            c.exit_code,
            c.reason
        ));
    }
    for v in &judgment.fence_violations {
        lines.push(format!("- FENCE VIOLATION: {} ({})", v.path, v.reason));
    }
    lines.join("\n")
}

fn format_section_6(open_unknowns: &[String], owner_notes: &[String]) -> String {
    let mut seen = Vec::new();
    let mut lines = Vec::new();
    for item in open_unknowns {
        let norm = normalised(item);
        if !norm.is_empty() && !seen.contains(&norm) {
            seen.push(norm);
            lines.push(format!("- Unknown: {item}"));
        }
    }
    for note in owner_notes {
        let norm = normalised(note);
        if !norm.is_empty() && !seen.contains(&norm) {
            seen.push(norm);
            lines.push(format!("- Owner note: {note}"));
        }
    }
    lines.join("\n")
}

fn section_block(heading: &str, body: &str) -> String {
    let trimmed = body.trim_end();
    if trimmed.is_empty() {
        heading.to_string()
    } else {
        format!("{heading}\n{trimmed}")
    }
}

fn assemble(s1: &str, s2: &str, s3: &str, s4: &str, s5: &str, s6: &str) -> String {
    [
        section_block("## 1. Star brief", s1),
        section_block("## 2. Code map", s2),
        section_block("## 3. Standing", s3),
        section_block("## 4. Handoff", s4),
        section_block("## 5. Failing output", s5),
        section_block("## 6. Open unknowns and owner notes", s6),
    ]
    .join("\n\n")
}

/// Build the six-section fresh-context catch-up packet within the probed window budget.
pub fn build_catch_up_packet(inputs: &PacketInputs<'_>) -> Result<CatchUpPacket, PacketError> {
    if inputs.window_tokens == 0 {
        return Err(PacketError::ZeroWindow);
    }
    let budget_bytes = inputs
        .window_tokens
        .saturating_mul(CHARS_PER_TOKEN)
        .saturating_mul(usize::from(inputs.budget_share_pct))
        / 100;

    let s1 = format_section_1(inputs.star);
    let shell_only = assemble(&s1, "", "", "", "", "");
    if shell_only.len() > budget_bytes {
        return Err(PacketError::BriefExceedsBudget {
            brief_bytes: shell_only.len(),
            budget_bytes,
        });
    }

    let s2 = inputs.code_map_snippet.trim();
    let s3 = format_section_3(inputs.round, inputs.tries_left, inputs.last_judgment);
    let s4 = if inputs.round == 0 {
        String::new()
    } else {
        inputs
            .last_handoff
            .map(HandoffRecord::render)
            .unwrap_or_default()
    };
    let s6 = format_section_6(inputs.open_unknowns, inputs.owner_notes);

    let full_failing = if inputs.round == 0 {
        String::new()
    } else {
        match inputs.last_judgment {
            Some(judgment) => {
                let mut blocks = Vec::new();
                for c in judgment.checks.iter().rev() {
                    if c.status != CheckValue::Good && !c.output_tail.is_empty() {
                        blocks.push(format!("### {}\n{}", c.name, c.output_tail));
                    }
                }
                blocks.join("\n\n")
            }
            None => String::new(),
        }
    };

    let base_len = assemble(&s1, s2, &s3, &s4, "", &s6).len();
    let mut trimmed_failing_output = false;
    let s5_overhead = usize::from(!full_failing.trim_end().is_empty());
    let s5 = if base_len + s5_overhead + full_failing.trim_end().len() <= budget_bytes {
        full_failing
    } else {
        trimmed_failing_output = true;
        let remaining = budget_bytes.saturating_sub(base_len + 1);
        if remaining == 0 {
            String::new()
        } else {
            tail_utf8(full_failing.trim_end(), remaining)
        }
    };

    let prompt = assemble(&s1, s2, &s3, &s4, &s5, &s6);
    let used_bytes = prompt.len();
    let missing_anchors =
        missing_from_summary(&prompt, &inputs.star.files_allowed, inputs.open_unknowns);

    Ok(CatchUpPacket {
        prompt,
        budget_bytes,
        used_bytes,
        trimmed_failing_output,
        missing_anchors,
    })
}
