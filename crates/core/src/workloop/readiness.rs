//! Star readiness classifier, brief compiler, and ghost split star proposer (`local-only`).

use serde::{Deserialize, Serialize};

use super::packet::{build_catch_up_packet, PacketError, PacketInputs, CHARS_PER_TOKEN};
use super::StarSpec;
use crate::CoreError;

pub const EASY_MAX_BRIEF_BYTES: usize = 6_000;
pub const MEDIUM_MAX_BRIEF_BYTES: usize = 12_000;
pub const HARD_MAX_BRIEF_BYTES: usize = 24_000;
pub const LOCAL_MAX_FILES_ALLOWED: usize = 6;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReadinessLevel {
    ReadyLocal,
    NeedsCloud,
    NeedsSplit,
    MissingSpec,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GhostSplitStar {
    pub sub_index: usize,
    pub title: String,
    pub files_allowed: Vec<String>,
    pub brief: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadinessReport {
    pub star_id: String,
    pub level: ReadinessLevel,
    pub brief_bytes: usize,
    pub size_cap_bytes: usize,
    pub window_budget_bytes: usize,
    pub reasons: Vec<String>,
    pub ghost_splits: Vec<GhostSplitStar>,
}

pub fn max_brief_bytes_for_size(size: &str) -> usize {
    match size {
        "easy" | "S" | "s" => EASY_MAX_BRIEF_BYTES,
        "medium" | "M" | "m" => MEDIUM_MAX_BRIEF_BYTES,
        "hard" | "L" | "l" => HARD_MAX_BRIEF_BYTES,
        _ => MEDIUM_MAX_BRIEF_BYTES,
    }
}

fn missing_prerequisites(star: &StarSpec) -> Vec<String> {
    let mut missing = Vec::new();
    if star.brief.trim().is_empty() {
        missing.push("missing brief".to_string());
    }
    if star.checks.is_empty() {
        missing.push("missing locked checks".to_string());
    }
    if star.files_allowed.is_empty() {
        missing.push("missing files_allowed".to_string());
    }
    missing
}

fn find_split_boundary(text: &str, target: usize) -> usize {
    let clamped = target.min(text.len());
    let mut idx = clamped;
    while idx > 0 && !text.is_char_boundary(idx) {
        idx -= 1;
    }
    if let Some(pos) = text[..idx].rfind("\n\n") {
        if pos > 0 {
            return pos + 2;
        }
    }
    if let Some(pos) = text[..idx].rfind('\n') {
        if pos > 0 {
            return pos + 1;
        }
    }
    if let Some(pos) = text[..idx].rfind(' ') {
        if pos > 0 {
            return pos + 1;
        }
    }
    if idx == 0 {
        return text.chars().next().map_or(0, char::len_utf8);
    }
    idx
}

fn split_brief_chunks(brief: &str, cap: usize) -> Vec<String> {
    let safe_cap = cap.max(64);
    let mut parts = Vec::new();
    let mut rest = brief.trim();
    while !rest.is_empty() {
        if rest.len() <= safe_cap {
            parts.push(rest.to_string());
            break;
        }
        let target = if rest.len() <= safe_cap * 2 {
            rest.len() / 2
        } else {
            safe_cap
        };
        let cut = find_split_boundary(rest, target);
        let (head, tail) = rest.split_at(cut);
        let trimmed_head = head.trim();
        if !trimmed_head.is_empty() {
            parts.push(trimmed_head.to_string());
        }
        rest = tail.trim_start();
    }
    parts
}

pub fn propose_ghost_splits(star: &StarSpec, max_files_per_split: usize) -> Vec<GhostSplitStar> {
    let per_split = max_files_per_split.max(1);
    let size_cap = max_brief_bytes_for_size(&star.size);

    if star.files_allowed.len() > per_split {
        let chunks: Vec<&[String]> = star.files_allowed.chunks(per_split).collect();
        let total = chunks.len();
        let brief_excerpt = if star.brief.len() > size_cap {
            let cut = find_split_boundary(&star.brief, size_cap.saturating_sub(160).max(64));
            format!("{} …", star.brief[..cut].trim_end())
        } else {
            star.brief.clone()
        };
        return chunks
            .into_iter()
            .enumerate()
            .map(|(i, chunk)| {
                let sub_index = i + 1;
                let file_list = chunk.join(", ");
                let brief = format!(
                    "Sub-star {sub_index}/{total} for {}: focus only on [{file_list}].\n\n{brief_excerpt}",
                    star.star_id(),
                );
                GhostSplitStar {
                    sub_index,
                    title: format!("{} (part {sub_index}/{total})", star.title),
                    files_allowed: chunk.to_vec(),
                    brief,
                }
            })
            .collect();
    }

    if star.brief.len() > size_cap {
        let parts = split_brief_chunks(&star.brief, size_cap);
        let total = parts.len();
        return parts
            .into_iter()
            .enumerate()
            .map(|(i, brief)| {
                let sub_index = i + 1;
                GhostSplitStar {
                    sub_index,
                    title: format!("{} (part {sub_index}/{total})", star.title),
                    files_allowed: star.files_allowed.clone(),
                    brief,
                }
            })
            .collect();
    }

    Vec::new()
}

pub fn evaluate_readiness(
    star: &StarSpec,
    local_window_tokens: usize,
    packet_share_pct: u8,
) -> ReadinessReport {
    let star_id = star.star_id();
    let brief_bytes = star.brief.len();
    let size_cap_bytes = max_brief_bytes_for_size(&star.size);
    let window_budget_bytes = local_window_tokens
        .saturating_mul(CHARS_PER_TOKEN)
        .saturating_mul(usize::from(packet_share_pct))
        / 100;

    let missing = missing_prerequisites(star);
    if !missing.is_empty() {
        return ReadinessReport {
            star_id,
            level: ReadinessLevel::MissingSpec,
            brief_bytes,
            size_cap_bytes,
            window_budget_bytes,
            reasons: missing,
            ghost_splits: Vec::new(),
        };
    }

    let mut split_reasons = Vec::new();
    if brief_bytes > HARD_MAX_BRIEF_BYTES {
        split_reasons.push(format!(
            "brief size {brief_bytes} bytes exceeds hard cap {HARD_MAX_BRIEF_BYTES} bytes"
        ));
    }
    if brief_bytes > size_cap_bytes {
        split_reasons.push(format!(
            "brief size {brief_bytes} bytes exceeds size '{}' cap {size_cap_bytes} bytes",
            star.size
        ));
    }

    let inputs = PacketInputs {
        star,
        code_map_snippet: "",
        round: 0,
        tries_left: 3,
        last_judgment: None,
        last_handoff: None,
        open_unknowns: &[],
        owner_notes: &[],
        window_tokens: local_window_tokens,
        budget_share_pct: packet_share_pct,
    };
    match build_catch_up_packet(&inputs) {
        Ok(_) => {}
        Err(PacketError::BriefExceedsBudget {
            brief_bytes: actual,
            budget_bytes,
        }) => {
            split_reasons.push(format!(
                "catch-up packet brief {actual} bytes exceeds local window budget {budget_bytes} bytes"
            ));
        }
        Err(PacketError::ZeroWindow) => {
            split_reasons.push("local window budget is zero tokens".to_string());
        }
    }

    if !split_reasons.is_empty() {
        return ReadinessReport {
            star_id,
            level: ReadinessLevel::NeedsSplit,
            brief_bytes,
            size_cap_bytes,
            window_budget_bytes,
            reasons: split_reasons,
            ghost_splits: propose_ghost_splits(star, 3),
        };
    }

    let mut cloud_reasons = Vec::new();
    if star.files_allowed.len() > LOCAL_MAX_FILES_ALLOWED {
        cloud_reasons.push(format!(
            "files_allowed count {} exceeds local limit {LOCAL_MAX_FILES_ALLOWED}",
            star.files_allowed.len()
        ));
    }
    if matches!(star.size.as_str(), "hard" | "L" | "l") {
        cloud_reasons.push(format!(
            "size '{}' is recommended for cloud tier",
            star.size
        ));
    }

    if !cloud_reasons.is_empty() {
        return ReadinessReport {
            star_id,
            level: ReadinessLevel::NeedsCloud,
            brief_bytes,
            size_cap_bytes,
            window_budget_bytes,
            reasons: cloud_reasons,
            ghost_splits: propose_ghost_splits(star, 3),
        };
    }

    ReadinessReport {
        star_id,
        level: ReadinessLevel::ReadyLocal,
        brief_bytes,
        size_cap_bytes,
        window_budget_bytes,
        reasons: Vec::new(),
        ghost_splits: Vec::new(),
    }
}

pub fn compile_brief(star: &StarSpec) -> Result<String, CoreError> {
    let missing = missing_prerequisites(star);
    if !missing.is_empty() {
        return Err(CoreError::Refused(format!(
            "star {} is missing prerequisites: {}",
            star.star_id(),
            missing.join(", ")
        )));
    }

    let size_cap = max_brief_bytes_for_size(&star.size);
    if star.brief.len() > size_cap {
        return Err(CoreError::Refused(format!(
            "star {} brief ({} bytes) exceeds declared size '{}' cap ({size_cap} bytes)",
            star.star_id(),
            star.brief.len(),
            star.size
        )));
    }

    let mut out = String::new();
    out.push_str(&format!("# {} — {}\n\n", star.star_id(), star.title));
    out.push_str(&format!("**Size:** `{}`\n\n", star.size));
    out.push_str("## Brief\n\n");
    out.push_str(star.brief.trim());
    out.push_str("\n\n## Allowed Files\n\n");
    for file in &star.files_allowed {
        out.push_str(&format!("- `{file}`\n"));
    }
    if !star.locked_test_files.is_empty() {
        out.push_str("\n## Locked Test Files\n\n");
        for file in &star.locked_test_files {
            out.push_str(&format!("- `{file}`\n"));
        }
    }
    out.push_str("\n## Locked Checks\n\n");
    for check in &star.checks {
        let req = if check.required_for_good {
            "required"
        } else {
            "optional"
        };
        out.push_str(&format!(
            "- **{}** ({req}): `{}`\n",
            check.name, check.command
        ));
    }

    Ok(out)
}
