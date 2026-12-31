//! Pure-Rust prep-loop node-to-`StarSpec` compiler enforcing disjoint
//! `files_allowed` and `locked_test_files` fences (`docs/work-loop.md`).

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::roadmap::graph::SpecFile;
use crate::workloop::{compile_brief, evaluate_readiness, LockedCheck, ReadinessReport, StarSpec};
use crate::CoreError;

pub const DEFAULT_PREP_WINDOW_TOKENS: usize = 32_768;
pub const DEFAULT_PREP_PACKET_SHARE_PCT: u8 = 50;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrepNodeInput {
    pub repo: String,
    pub issue: u64,
    pub title: String,
    pub size: String,
    pub problem: String,
    pub acceptance: Vec<String>,
    pub context_notes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompiledPrepStar {
    pub spec: StarSpec,
    pub readiness: ReadinessReport,
    pub compiled_brief: Option<String>,
}

fn validate_node_id(node_id: &str) -> Result<(), CoreError> {
    if node_id.is_empty()
        || !node_id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        || node_id.starts_with('-')
        || node_id.ends_with('-')
    {
        return Err(CoreError::Refused(format!(
            "invalid node id `{node_id}`: must be lowercase ASCII [a-z0-9-]"
        )));
    }
    Ok(())
}

fn validate_repo(repo: &str) -> Result<(), CoreError> {
    let mut parts = repo.split('/');
    let Some(owner) = parts.next() else {
        return Err(CoreError::Refused("repo must be owner/name".into()));
    };
    let Some(name) = parts.next() else {
        return Err(CoreError::Refused("repo must be owner/name".into()));
    };
    if parts.next().is_some()
        || owner.is_empty()
        || name.is_empty()
        || owner == "."
        || name == "."
        || repo.contains("..")
        || repo.contains('\\')
        || repo.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return Err(CoreError::Refused(format!(
            "invalid repo `{repo}`: expected strict owner/name"
        )));
    }
    Ok(())
}

fn normalize_size(size: &str) -> Result<String, CoreError> {
    match size.trim().to_ascii_lowercase().as_str() {
        "easy" => Ok("easy".to_string()),
        "medium" => Ok("medium".to_string()),
        "hard" => Ok("hard".to_string()),
        other => Err(CoreError::Refused(format!(
            "invalid star size `{other}`: expected easy, medium, or hard"
        ))),
    }
}

fn validate_rel_paths(paths: &[String], field: &str) -> Result<Vec<String>, CoreError> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::with_capacity(paths.len());
    for raw in paths {
        if raw.is_empty()
            || raw != raw.trim()
            || raw.starts_with('/')
            || raw.ends_with('/')
            || raw.contains('\\')
            || raw.chars().any(char::is_control)
        {
            return Err(CoreError::Refused(format!(
                "invalid path `{raw}` in `{field}`"
            )));
        }
        for seg in raw.split('/') {
            if seg.is_empty() || seg == "." || seg == ".." {
                return Err(CoreError::Refused(format!(
                    "path traversal or empty segment in `{field}`: `{raw}`"
                )));
            }
        }
        if !seen.insert(raw.clone()) {
            return Err(CoreError::Refused(format!(
                "duplicate path `{raw}` in `{field}`"
            )));
        }
        out.push(raw.clone());
    }
    Ok(out)
}

fn parse_locked_checks(verify: &[Value]) -> Result<Vec<LockedCheck>, CoreError> {
    if verify.is_empty() {
        return Err(CoreError::Refused(
            "prep node `verify` must define at least one locked check".to_string(),
        ));
    }
    let mut seen_names = BTreeSet::new();
    let mut checks = Vec::with_capacity(verify.len());
    for entry in verify {
        let obj = entry.as_object().ok_or_else(|| {
            CoreError::Parse("each `verify` item must be a JSON object".to_string())
        })?;
        let name = obj
            .get("name")
            .and_then(Value::as_str)
            .ok_or_else(|| CoreError::Parse("`verify` item missing string `name`".to_string()))?;
        let cmd = obj
            .get("cmd")
            .and_then(Value::as_str)
            .ok_or_else(|| CoreError::Parse("`verify` item missing string `cmd`".to_string()))?;

        if name.trim().is_empty() || name.chars().any(char::is_control) {
            return Err(CoreError::Refused(
                "locked check `name` must be non-empty without control characters".to_string(),
            ));
        }
        if cmd.trim().is_empty() || cmd.chars().any(char::is_control) {
            return Err(CoreError::Refused(format!(
                "locked check `{name}` `cmd` must be single-line without control characters"
            )));
        }
        if !seen_names.insert(name.to_string()) {
            return Err(CoreError::Refused(format!(
                "duplicate locked check name `{name}`"
            )));
        }

        let required_for_good = match obj.get("required_for_good") {
            None | Some(Value::Null) => true,
            Some(Value::Bool(b)) => *b,
            Some(_) => {
                return Err(CoreError::Parse(format!(
                    "locked check `{name}` `required_for_good` must be a boolean"
                )))
            }
        };

        checks.push(LockedCheck {
            name: name.trim().to_string(),
            command: cmd.trim().to_string(),
            required_for_good,
        });
    }
    Ok(checks)
}

pub fn compile_prep_star(
    input: &PrepNodeInput,
    node_json: &str,
    expected_node_id: &str,
) -> Result<CompiledPrepStar, CoreError> {
    compile_prep_star_with_window(
        input,
        node_json,
        expected_node_id,
        DEFAULT_PREP_WINDOW_TOKENS,
        DEFAULT_PREP_PACKET_SHARE_PCT,
    )
}

pub fn compile_prep_star_with_window(
    input: &PrepNodeInput,
    node_json: &str,
    expected_node_id: &str,
    local_window_tokens: usize,
    packet_share_pct: u8,
) -> Result<CompiledPrepStar, CoreError> {
    validate_node_id(expected_node_id)?;
    validate_repo(&input.repo)?;
    if input.issue == 0 {
        return Err(CoreError::Refused("issue number must be >= 1".to_string()));
    }
    let title = input.title.trim();
    if title.is_empty() || title.chars().any(char::is_control) {
        return Err(CoreError::Refused(
            "star title must be non-empty without control characters".to_string(),
        ));
    }
    if local_window_tokens == 0 || packet_share_pct == 0 || packet_share_pct > 100 {
        return Err(CoreError::Refused(
            "local_window_tokens must be > 0 and packet_share_pct within 1..=100".to_string(),
        ));
    }
    if input.problem.trim().is_empty() || input.problem.contains('\0') {
        return Err(CoreError::Refused(
            "prep problem statement must be non-empty without NUL bytes".to_string(),
        ));
    }
    if input.acceptance.is_empty()
        || input
            .acceptance
            .iter()
            .any(|a| a.trim().is_empty() || a.contains('\0'))
    {
        return Err(CoreError::Refused(
            "prep acceptance criteria must be non-empty without blank items or NUL bytes"
                .to_string(),
        ));
    }
    if input.context_notes.iter().any(|n| n.contains('\0')) {
        return Err(CoreError::Refused(
            "prep context_notes must not contain NUL bytes".to_string(),
        ));
    }
    let size = normalize_size(&input.size)?;

    let spec_file: SpecFile = serde_json::from_str(node_json)
        .map_err(|e| CoreError::Parse(format!("invalid node spec JSON: {e}")))?;
    if spec_file.id.as_deref() != Some(expected_node_id) {
        return Err(CoreError::Refused(format!(
            "node spec id {:?} does not match expected `{expected_node_id}`",
            spec_file.id
        )));
    }

    let files_allowed = validate_rel_paths(&spec_file.files_allowed, "files_allowed")?;
    let locked_test_files = validate_rel_paths(&spec_file.test_files, "test_files")?;
    let code_map_modules = validate_rel_paths(&spec_file.code_map_entries, "code_map_entries")?;

    if files_allowed.is_empty() {
        return Err(CoreError::Refused(
            "prep node `files_allowed` must not be empty".to_string(),
        ));
    }
    if locked_test_files.is_empty() {
        return Err(CoreError::Refused(
            "prep node `test_files` must not be empty".to_string(),
        ));
    }

    let allowed_set: BTreeSet<&str> = files_allowed.iter().map(String::as_str).collect();
    let test_set: BTreeSet<&str> = locked_test_files.iter().map(String::as_str).collect();
    for test_path in &locked_test_files {
        if allowed_set.contains(test_path.as_str()) {
            return Err(CoreError::Refused(format!(
                "locked test file `{test_path}` must not appear in `files_allowed`"
            )));
        }
    }
    for cm_path in &code_map_modules {
        if test_set.contains(cm_path.as_str()) {
            return Err(CoreError::Refused(format!(
                "code_map_entries path `{cm_path}` must not overlap `test_files`"
            )));
        }
    }
    let touches_crate_src = files_allowed.iter().any(|p| {
        (p.starts_with("crates/core/src/") || p.starts_with("crates/cli/src/"))
            && p.ends_with(".rs")
    });
    if touches_crate_src && code_map_modules.is_empty() {
        return Err(CoreError::Refused(
            "prep node touching crates/*/src/*.rs must list `code_map_entries`".to_string(),
        ));
    }

    let checks = parse_locked_checks(&spec_file.verify)?;
    let mut brief = input.problem.trim().to_string();
    if !input.acceptance.is_empty() {
        if !brief.is_empty() {
            brief.push_str("\n\n");
        }
        brief.push_str("### Acceptance\n");
        for item in &input.acceptance {
            brief.push_str("- ");
            brief.push_str(item.trim());
            brief.push('\n');
        }
    }
    if !input.context_notes.is_empty() {
        if !brief.is_empty() {
            brief.push('\n');
        }
        brief.push_str("### Context\n");
        for note in &input.context_notes {
            brief.push_str("- ");
            brief.push_str(note.trim());
            brief.push('\n');
        }
    }

    let spec = StarSpec {
        repo: input.repo.clone(),
        issue: input.issue,
        node_id: Some(expected_node_id.to_string()),
        title: title.to_string(),
        size,
        brief: brief.trim().to_string(),
        files_allowed,
        locked_test_files,
        code_map_modules,
        checks,
    };
    let readiness = evaluate_readiness(&spec, local_window_tokens, packet_share_pct);
    let compiled_brief = compile_brief(&spec).ok();

    Ok(CompiledPrepStar {
        spec,
        readiness,
        compiled_brief,
    })
}

pub fn compile_prep_star_from_repo_root(
    repo_root: &Path,
    input: &PrepNodeInput,
    node_id: &str,
) -> Result<CompiledPrepStar, CoreError> {
    validate_node_id(node_id)?;
    let path = repo_root
        .join("roadmap")
        .join("nodes")
        .join(format!("{node_id}.json"));
    let raw = fs::read_to_string(&path)
        .map_err(|e| CoreError::Io(format!("read {}: {e}", path.display())))?;
    compile_prep_star(input, &raw, node_id)
}
