//! Stage 8 design-pass scene manifest auditor and draft validator (`R04`, `SKY-10`).
//!
//! Enforces the 2026-12-25 owner ruling: every view in [`VIEW_FEATURES`] must be
//! rendered to valid PNG screenshots and reviewed alongside drafted `design-pass`
//! issues carrying the `SKY-10` `feature:<id>` label before anything is filed.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::sky::labels::{design_pass_label, VIEW_FEATURES};
use crate::CoreError;

/// Standard 8-byte PNG file signature (`\x89PNG\r\n\x1a\n`).
pub const PNG_SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1a, b'\n'];

/// Scene screenshot coverage for a single core view.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesignPassSceneStatus {
    pub view: String,
    pub feature_label: String,
    pub matched_files: Vec<String>,
    pub valid_png_count: usize,
    pub invalid_files: Vec<String>,
    pub covered: bool,
}

/// Summary of auditing a scene output directory (`app/scenes-out/`) across all 7 core views.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesignPassManifestReport {
    pub views: Vec<DesignPassSceneStatus>,
    pub missing_views: Vec<String>,
    pub invalid_png_files: Vec<String>,
    pub all_views_covered: bool,
    pub ready_for_owner_review: bool,
}

/// Drafted Stage 8 `design-pass` issue candidate awaiting owner review.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesignPassDraftInput {
    pub title: String,
    pub summary: String,
    pub views: Vec<String>,
    pub screenshots: Vec<String>,
    pub owner_approved: bool,
}

/// Validated Stage 8 `design-pass` issue draft with `SKY-10` labels and owner gate flag.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValidatedDesignPassDraft {
    pub title: String,
    pub body: String,
    pub labels: Vec<String>,
    pub views: Vec<String>,
    pub screenshots: Vec<String>,
    pub ready_to_file: bool,
}

fn is_valid_png(path: &Path) -> bool {
    let Ok(bytes) = fs::read(path) else {
        return false;
    };
    bytes.len() > PNG_SIGNATURE.len() && bytes.starts_with(&PNG_SIGNATURE)
}

fn matches_view_stem(stem_lower: &str, view: &str) -> bool {
    if stem_lower == view {
        return true;
    }
    let dash = format!("{view}-");
    let under = format!("{view}_");
    let dot = format!("{view}.");
    stem_lower.starts_with(&dash) || stem_lower.starts_with(&under) || stem_lower.starts_with(&dot)
}

/// Audits `scenes_dir` for valid PNG captures covering every view in [`VIEW_FEATURES`].
pub fn audit_scene_directory(scenes_dir: &Path) -> Result<DesignPassManifestReport, CoreError> {
    if !scenes_dir.is_dir() {
        let msg = format!("scenes directory does not exist: {}", scenes_dir.display());
        return Err(CoreError::Io(msg));
    }

    let mut png_entries: Vec<(String, String, bool)> = Vec::new();
    let entries = fs::read_dir(scenes_dir)
        .map_err(|e| CoreError::Io(format!("read scenes dir {}: {e}", scenes_dir.display())))?;
    for entry in entries {
        let entry = entry.map_err(|e| {
            CoreError::Io(format!("iterate scenes dir {}: {e}", scenes_dir.display()))
        })?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let lower = name.to_ascii_lowercase();
        if !lower.ends_with(".png") {
            continue;
        }
        let stem = lower.trim_end_matches(".png").to_string();
        let valid = is_valid_png(&path);
        png_entries.push((name, stem, valid));
    }
    png_entries.sort_by(|a, b| a.0.cmp(&b.0));

    let mut invalid_set = BTreeSet::new();
    for (name, _, valid) in &png_entries {
        if !valid {
            invalid_set.insert(name.clone());
        }
    }

    let mut views = Vec::with_capacity(VIEW_FEATURES.len());
    let mut missing_views = Vec::new();

    for &(view_name, _) in VIEW_FEATURES {
        let view_slice = [view_name];
        let feature_label = design_pass_label(&view_slice);
        let mut matched_files = Vec::new();
        let mut invalid_files = Vec::new();
        let mut valid_png_count = 0usize;

        for (file_name, stem, valid) in &png_entries {
            if matches_view_stem(stem, view_name) {
                matched_files.push(file_name.clone());
                if *valid {
                    valid_png_count += 1;
                } else {
                    invalid_files.push(file_name.clone());
                }
            }
        }

        let covered = valid_png_count > 0 && invalid_files.is_empty();
        if !covered {
            missing_views.push(view_name.to_string());
        }
        views.push(DesignPassSceneStatus {
            view: view_name.to_string(),
            feature_label,
            matched_files,
            valid_png_count,
            invalid_files,
            covered,
        });
    }

    let invalid_png_files: Vec<String> = invalid_set.into_iter().collect();
    let all_views_covered = missing_views.is_empty();
    let ready_for_owner_review = all_views_covered && invalid_png_files.is_empty();

    Ok(DesignPassManifestReport {
        views,
        missing_views,
        invalid_png_files,
        all_views_covered,
        ready_for_owner_review,
    })
}

fn validate_known_view(raw: &str) -> Result<String, CoreError> {
    let trimmed = raw.trim().to_ascii_lowercase();
    if trimmed.is_empty() || trimmed.chars().any(char::is_control) {
        return Err(CoreError::Refused(
            "design-pass view name must not be empty".to_string(),
        ));
    }
    let known = trimmed == "shell"
        || VIEW_FEATURES
            .iter()
            .any(|(name, _)| name.eq_ignore_ascii_case(&trimmed));
    if !known {
        let msg = format!("unknown design-pass view `{raw}`");
        return Err(CoreError::Refused(msg));
    }
    Ok(trimmed)
}

fn validate_screenshot_rel(raw: &str, scenes_dir: Option<&Path>) -> Result<String, CoreError> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed != raw
        || trimmed.starts_with('/')
        || trimmed.contains('\\')
        || trimmed.contains("..")
        || trimmed.chars().any(char::is_control)
        || !trimmed.to_ascii_lowercase().ends_with(".png")
    {
        let msg = format!(
            "invalid screenshot filename `{raw}`: must be a safe relative .png path"
        );
        return Err(CoreError::Refused(msg));
    }
    if let Some(dir) = scenes_dir {
        let full = dir.join(trimmed);
        if !full.is_file() || !is_valid_png(&full) {
            let msg = format!(
                "screenshot `{trimmed}` is missing or not a valid PNG in {}",
                dir.display()
            );
            return Err(CoreError::Refused(msg));
        }
    }
    Ok(trimmed.to_string())
}

/// Validates a Stage 8 `design-pass` draft issue and assigns its `SKY-10` labels.
///
/// `ready_to_file` is `true` only when `input.owner_approved` is explicitly `true`,
/// preserving the 2026-12-25 owner review gate before any issue is filed.
pub fn prepare_design_pass_draft(
    input: &DesignPassDraftInput,
    scenes_dir: Option<&Path>,
) -> Result<ValidatedDesignPassDraft, CoreError> {
    let title = input.title.trim();
    if title.is_empty() || title.chars().any(char::is_control) {
        return Err(CoreError::Refused(
            "design-pass draft title must be non-empty single-line text".to_string(),
        ));
    }
    let summary = input.summary.trim();
    let bad_summary_ctrl = summary
        .chars()
        .any(|c| c != '\n' && c != '\t' && c.is_control());
    if summary.is_empty() || bad_summary_ctrl {
        return Err(CoreError::Refused(
            "design-pass draft summary must be non-empty clean text".to_string(),
        ));
    }
    if input.views.is_empty() {
        return Err(CoreError::Refused(
            "design-pass draft must reference at least one view".to_string(),
        ));
    }
    if input.screenshots.is_empty() {
        return Err(CoreError::Refused(
            "design-pass draft must attach at least one PNG screenshot".to_string(),
        ));
    }

    let mut canonical_views = Vec::new();
    for v in &input.views {
        let norm = validate_known_view(v)?;
        if !canonical_views.contains(&norm) {
            canonical_views.push(norm);
        }
    }

    let mut clean_shots = Vec::new();
    for shot in &input.screenshots {
        let norm = validate_screenshot_rel(shot, scenes_dir)?;
        if !clean_shots.contains(&norm) {
            clean_shots.push(norm);
        }
    }

    let view_refs: Vec<&str> = canonical_views.iter().map(String::as_str).collect();
    let feature_label = design_pass_label(&view_refs);
    let labels = vec!["design-pass".to_string(), feature_label];

    let mut body = format!(
        "## Design Pass Finding\n\n{summary}\n\n### Views\n"
    );
    for v in &canonical_views {
        body.push_str(&format!("- `{v}`\n"));
    }
    body.push_str("\n### Scene Screenshots\n");
    for shot in &clean_shots {
        body.push_str(&format!("- `{shot}`\n"));
    }

    Ok(ValidatedDesignPassDraft {
        title: title.to_string(),
        body,
        labels,
        views: canonical_views,
        screenshots: clean_shots,
        ready_to_file: input.owner_approved,
    })
}
