//! SKY-8, FD-1 (`#302`): Sky project prompt panel packet builder that packages
//! the currently open project (stage, celestial body, galaxy distance, drift,
//! focused star, open issues/PRs, and `reuses:`) as bounded UTF-8 context for
//! the front-door chat without spawning subprocesses or calling GitHub.

use serde::{Deserialize, Serialize};

use crate::github::RepoSnapshot;
use crate::sky::codemap;
use crate::sky::drift;
use crate::sky::features::{self, FeatureBlock};
use crate::sky::universe::{
    classify_project_celestial_body, validate_repo_slug, CelestialBody, CelestialStage,
};
use crate::workloop::trim::cap_head_utf8;
use crate::CoreError;

/// Default maximum byte budget for a Sky project prompt panel packet (16 KiB).
pub const DEFAULT_PROMPT_PANEL_MAX_BYTES: usize = 16 * 1024;

/// Minimum supported byte budget so mandatory project framing and ask fit cleanly.
pub const MIN_PROMPT_PANEL_MAX_BYTES: usize = 512;

/// Inputs to assemble a Sky project prompt panel context packet.
#[derive(Debug, Clone)]
pub struct PromptPanelInput<'a> {
    pub snapshot: &'a RepoSnapshot,
    pub focused_issue: Option<u64>,
    pub galaxy_distance: Option<f64>,
    pub priority_rank: Option<usize>,
    pub today_iso: &'a str,
    pub user_ask: &'a str,
    pub max_bytes: usize,
}

/// Deterministic context packet ready to hand to `frontdoor::ask`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProjectPromptPacket {
    pub repo: String,
    pub stage: CelestialStage,
    pub body: CelestialBody,
    pub focused_issue: Option<u64>,
    pub open_issues: usize,
    pub open_prs: usize,
    pub drift_count: usize,
    pub reuse_repos: Vec<String>,
    pub used_bytes: usize,
    pub max_bytes: usize,
    pub truncated: bool,
    pub prompt: String,
}

fn sanitize_inline(text: &str) -> String {
    let collapsed: String = text
        .chars()
        .map(|c| {
            if c == '\n' || c == '\r' || c == '\t' || c.is_control() {
                ' '
            } else {
                c
            }
        })
        .collect();
    collapsed.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn sanitize_multiline(text: &str) -> String {
    let filtered: String = text
        .chars()
        .filter(|c| *c == '\n' || *c == '\t' || !c.is_control())
        .collect();
    filtered.trim().to_string()
}

/// Builds a bounded, UTF-8-safe project context prompt packet for the Sky prompt panel.
pub fn build_project_prompt_packet(
    input: &PromptPanelInput<'_>,
) -> Result<ProjectPromptPacket, CoreError> {
    let repo_name = &input.snapshot.repo;
    validate_repo_slug(repo_name)?;
    let ask_clean = sanitize_multiline(input.user_ask);
    if ask_clean.is_empty() {
        let msg = "project prompt panel ask must not be empty".to_string();
        return Err(CoreError::Refused(msg));
    }
    let max_b = input.max_bytes;
    if max_b < MIN_PROMPT_PANEL_MAX_BYTES {
        let msg = format!(
            "project prompt panel max_bytes ({max_b}) must be at least {MIN_PROMPT_PANEL_MAX_BYTES}"
        );
        return Err(CoreError::Refused(msg));
    }
    if let Some(d) = input.galaxy_distance {
        let valid = d.is_finite() && (0.0..=1.0).contains(&d);
        if !valid {
            let msg = format!("galaxy_distance must be finite within 0.0..=1.0, got {d}");
            return Err(CoreError::Refused(msg));
        }
    }

    let focused = match input.focused_issue {
        Some(num) => {
            if num == 0 {
                let msg = "focused_issue number must be >= 1".to_string();
                return Err(CoreError::Refused(msg));
            }
            let Some(issue) = input.snapshot.issues.iter().find(|i| i.number == num) else {
                let msg = format!("focused issue #{num} is not in snapshot for `{repo_name}`");
                return Err(CoreError::Refused(msg));
            };
            Some(issue)
        }
        None => None,
    };

    let classification = classify_project_celestial_body(input.snapshot)?;
    let roadmap_text = input.snapshot.roadmap_md.as_deref().unwrap_or("");
    let block = if roadmap_text.trim().is_empty() {
        FeatureBlock {
            updated: None,
            features: Vec::new(),
        }
    } else {
        features::parse(roadmap_text)?
    };
    let drift_items = drift::find(&input.snapshot.issues, &block, input.today_iso);
    let code_map_text = input.snapshot.code_map_md.as_deref().unwrap_or("");
    let reuses = codemap::reuses(code_map_text);
    let reuse_repos: Vec<String> = reuses.iter().map(|r| sanitize_inline(&r.repo)).collect();

    let open_issues_list: Vec<_> = input
        .snapshot
        .issues
        .iter()
        .filter(|i| i.state.eq_ignore_ascii_case("open"))
        .collect();
    let open_prs_list: Vec<_> = input
        .snapshot
        .pulls
        .iter()
        .filter(|p| p.state.eq_ignore_ascii_case("open"))
        .collect();

    let st_str = classification.stage.as_str();
    let bd_str = classification.body.as_str();
    let br = classification.brightness;
    let open_cnt = open_issues_list.len();
    let closed_cnt = classification.closed_stars;
    let pr_cnt = open_prs_list.len();
    let drift_cnt = drift_items.len();

    let mut header = format!("# Project Context: {repo_name}\nStage: {st_str} ({bd_str})\n");
    let stats_line = format!(
        "Brightness: {br:.2} | Open stars: {open_cnt} | Closed stars: {closed_cnt} | Open PRs: {pr_cnt} | Drift: {drift_cnt}\n"
    );
    header.push_str(&stats_line);
    if let Some(rank) = input.priority_rank {
        let rank_one = rank + 1;
        header.push_str(&format!("Priority rank: {rank_one}\n"));
    }
    if let Some(dist) = input.galaxy_distance {
        header.push_str(&format!("Galaxy distance from centre: {dist:.2}\n"));
    }

    if let Some(star) = focused {
        let labels = if star.labels.is_empty() {
            "none".to_string()
        } else {
            let cleaned: Vec<String> = star.labels.iter().map(|l| sanitize_inline(l)).collect();
            cleaned.join(", ")
        };
        let excerpt = cap_head_utf8(&sanitize_multiline(&star.body), 600);
        let num = star.number;
        let title = sanitize_inline(&star.title);
        let state = sanitize_inline(&star.state);
        let focus_head = format!("\n## Focused Star\n- #{num}: {title} [{state}] ({labels})\n");
        header.push_str(&focus_head);
        if !excerpt.is_empty() {
            header.push_str(&format!("{excerpt}\n"));
        }
    }

    let ask_section = format!("\n## Ask\n{ask_clean}\n");
    let mandatory_bytes = header.len() + ask_section.len();
    if mandatory_bytes > max_b {
        let msg = format!(
            "mandatory project header and ask ({mandatory_bytes} bytes) exceed max_bytes ({max_b})"
        );
        return Err(CoreError::Refused(msg));
    }

    let mut optional = String::new();
    if !open_issues_list.is_empty() {
        optional.push_str("\n## Open Stars\n");
        for issue in open_issues_list.iter().take(25) {
            let num = issue.number;
            let title = sanitize_inline(&issue.title);
            optional.push_str(&format!("- #{num}: {title}\n"));
        }
    }
    if !open_prs_list.is_empty() {
        optional.push_str("\n## Open Pull Requests\n");
        for pr in open_prs_list.iter().take(15) {
            let num = pr.number;
            let title = sanitize_inline(&pr.title);
            let ci = sanitize_inline(&pr.ci_on_head);
            optional.push_str(&format!("- PR #{num}: {title} (ci: {ci})\n"));
        }
    }
    if !reuses.is_empty() {
        optional.push_str("\n## Reuses\n");
        for reuse in &reuses {
            let r_repo = sanitize_inline(&reuse.repo);
            let r_what = sanitize_inline(&reuse.what);
            optional.push_str(&format!("- {r_repo}: {r_what}\n"));
        }
    }

    let available_optional = max_b - mandatory_bytes;
    let (kept_optional, truncated) = if optional.len() <= available_optional {
        (optional, false)
    } else {
        let notice = "\n...[context trimmed to fit budget]\n";
        if available_optional <= notice.len() {
            (String::new(), true)
        } else {
            let mut capped = cap_head_utf8(&optional, available_optional - notice.len());
            capped.push_str(notice);
            (capped, true)
        }
    };

    let prompt = format!("{header}{kept_optional}{ask_section}");
    let used_bytes = prompt.len();

    Ok(ProjectPromptPacket {
        repo: repo_name.clone(),
        stage: classification.stage,
        body: classification.body,
        focused_issue: input.focused_issue,
        open_issues: open_cnt,
        open_prs: pr_cnt,
        drift_count: drift_cnt,
        reuse_repos,
        used_bytes,
        max_bytes: max_b,
        truncated,
        prompt,
    })
}
