//! `switchboard waiting list` and `switchboard score sample --spec <id|path>` (Wave 27).

use std::collections::{BTreeMap, HashMap};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use serde_json::{json, Value};
use switchboard_core::clock::{Clock, SystemClock};
use switchboard_core::error::{CoreError, ErrorBody, ErrorCode};
use switchboard_core::lock::write_whole;
use switchboard_core::runner::score::{score_sample, Grader, ScoreRow, SpecProposer};
use switchboard_core::runner::spec::{self, Scorer, Spec};
use switchboard_core::runner::state::RunState;
use switchboard_core::runner::waiting::RunnerItems;

use super::cli_roadmap::data_dir;

const NOT_NOW_EXIT: u8 = 75;

/// Intercept `switchboard waiting list [--json]` and `switchboard score ...`.
///
/// Bare `switchboard waiting [--json]` returns `None` so `cli::run` continues to serve the
/// merged Waiting on you view untouched.
pub fn command(argv: &[String]) -> Option<ExitCode> {
    if argv.first().map(String::as_str) == Some("help")
        || argv
            .iter()
            .any(|w| matches!(w.as_str(), "--help" | "-h" | "--version" | "-V"))
    {
        return None;
    }
    let mut words: Vec<&str> = Vec::new();
    let mut want_json = false;
    let mut role_missing = false;
    let mut i = 0;
    while i < argv.len() {
        match argv[i].as_str() {
            "--json" => want_json = true,
            "--role" => {
                match argv.get(i + 1) {
                    Some(val) if !val.starts_with("--") => {}
                    _ => role_missing = true,
                }
                i += 2;
                continue;
            }
            w if w.starts_with("--role=") => {
                if w["--role=".len()..].is_empty() {
                    role_missing = true;
                }
            }
            w => words.push(w),
        }
        i += 1;
    }
    match words.first().copied() {
        Some("waiting") if words.get(1).copied() == Some("list") => {
            if role_missing {
                return Some(usage_err(want_json, "switchboard: --role needs a value"));
            }
            Some(cmd_waiting_list(&words[2..], want_json))
        }
        Some("score") => {
            if role_missing {
                return Some(usage_err(want_json, "switchboard: --role needs a value"));
            }
            Some(cmd_score(&words[1..], want_json))
        }
        _ => None,
    }
}

fn cmd_waiting_list(args: &[&str], want_json: bool) -> ExitCode {
    if let Some(extra) = args.first() {
        return usage_err(
            want_json,
            &format!("switchboard waiting list: unexpected argument `{extra}`"),
        );
    }
    let data = data_dir();
    let items = match RunnerItems::new(&data).list() {
        Ok(list) => list,
        Err(err) => return core_err(want_json, &err),
    };
    if items.is_empty() {
        if want_json {
            print_json(&json!({ "items": [] }));
        } else {
            println!("no runner items waiting");
        }
        return ExitCode::from(NOT_NOW_EXIT);
    }
    if want_json {
        print_json(&json!({ "items": items }));
    } else {
        for item in &items {
            println!(
                "{} | {} | {} | {} | {}",
                item.id, item.spec, item.step, item.unit, item.needs
            );
        }
    }
    ExitCode::SUCCESS
}

fn cmd_score(args: &[&str], want_json: bool) -> ExitCode {
    let Some(sub) = args.first().copied() else {
        return usage_err(
            want_json,
            "usage: switchboard score sample --spec <id|path> [--repo-root <dir>] [--json]",
        );
    };
    if sub != "sample" {
        return usage_err(
            want_json,
            &format!("switchboard score: unknown subcommand `{sub}` (expected `sample`)"),
        );
    }
    let rest = &args[1..];
    let mut spec_arg: Option<&str> = None;
    let mut repo_root: Option<&str> = None;
    let mut i = 0;
    while i < rest.len() {
        match rest[i] {
            "--spec" => {
                let Some(val) = rest.get(i + 1).copied().filter(|v| !v.starts_with("--")) else {
                    return usage_err(
                        want_json,
                        "switchboard score sample: `--spec` needs a value",
                    );
                };
                spec_arg = Some(val);
                i += 2;
                continue;
            }
            "--repo-root" => {
                let Some(val) = rest.get(i + 1).copied().filter(|v| !v.starts_with("--")) else {
                    return usage_err(
                        want_json,
                        "switchboard score sample: `--repo-root` needs a value",
                    );
                };
                repo_root = Some(val);
                i += 2;
                continue;
            }
            other if other.starts_with('-') => {
                return usage_err(
                    want_json,
                    &format!("switchboard score sample: unknown flag `{other}`"),
                );
            }
            other => {
                return usage_err(
                    want_json,
                    &format!("switchboard score sample: unexpected argument `{other}`"),
                );
            }
        }
    }

    let Some(spec_arg) = spec_arg else {
        return usage_err(
            want_json,
            "usage: switchboard score sample --spec <id|path> [--repo-root <dir>] [--json]",
        );
    };

    let spec_path = resolve_spec_path(spec_arg, repo_root);
    let loaded_spec = match spec::load(&spec_path) {
        Ok(s) => s,
        Err(err) => return core_err(want_json, &err),
    };

    let data = data_dir();
    let runs = match load_runs_for_spec(&data, &loaded_spec.id) {
        Ok(r) => r,
        Err(err) => return core_err(want_json, &err),
    };
    let grader = match TranscriptGrader::from_data(&data, &loaded_spec.id) {
        Ok(g) => g,
        Err(err) => return core_err(want_json, &err),
    };
    let proposer = FileSpecProposer { data: data.clone() };
    let waiting = RunnerItems::new(&data);

    let report = match score_sample(
        &loaded_spec,
        &runs,
        &grader,
        &proposer,
        &waiting,
        SystemClock.now(),
    ) {
        Ok(r) => r,
        Err(err) => return core_err(want_json, &err),
    };

    if want_json {
        print_json(&json!({
            "spec": loaded_spec.id,
            "scores": report.rows,
            "failed": report.failed,
            "pr": report.pr,
            "waiting": report.waiting,
        }));
    } else {
        println!(
            "{}: {} score(s), {} failed",
            loaded_spec.id,
            report.rows.len(),
            report.failed.len()
        );
        if let Some(pr) = report.pr {
            println!("proposed spec diff PR #{pr}");
        }
    }
    ExitCode::SUCCESS
}

fn resolve_spec_path(spec_arg: &str, repo_root_opt: Option<&str>) -> PathBuf {
    let direct = PathBuf::from(spec_arg);
    if direct.is_file() {
        return direct;
    }
    let root = repo_root_opt
        .map(PathBuf::from)
        .or_else(|| {
            env::var_os("SWITCHBOARD_PIPELINE")
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
        })
        .unwrap_or_else(|| PathBuf::from("."));
    let name = spec_arg.strip_suffix(".json").unwrap_or(spec_arg);
    root.join("specs").join(format!("{name}.json"))
}

fn load_runs_for_spec(data: &Path, spec_id: &str) -> Result<Vec<RunState>, CoreError> {
    let safe_spec: String = spec_id
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let prefix = format!("{safe_spec}--");

    let mut by_unit: BTreeMap<String, RunState> = BTreeMap::new();
    let dirs = [
        (data.join("runner").join(spec_id), false),
        (data.join("runner"), true),
        (data.to_path_buf(), true),
    ];
    for (dir, require_prefix) in dirs {
        if !dir.is_dir() {
            continue;
        }
        let entries =
            fs::read_dir(&dir).map_err(|e| CoreError::Io(format!("{}: {e}", dir.display())))?;
        let mut paths: Vec<PathBuf> = Vec::new();
        for entry in entries {
            let path = entry
                .map_err(|e| CoreError::Io(format!("{}: {e}", dir.display())))?
                .path();
            if path.extension().and_then(|x| x.to_str()) != Some("json") {
                continue;
            }
            if require_prefix {
                let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                    continue;
                };
                if !name.starts_with(&prefix) {
                    continue;
                }
            }
            paths.push(path);
        }
        paths.sort();
        for path in paths {
            let text = fs::read_to_string(&path)
                .map_err(|e| CoreError::Io(format!("{}: {e}", path.display())))?;
            let state: RunState = serde_json::from_str(&text)
                .map_err(|e| CoreError::Parse(format!("{}: {e}", path.display())))?;
            if state.spec == spec_id {
                by_unit.entry(state.unit.clone()).or_insert(state);
            }
        }
    }
    Ok(by_unit.into_values().collect())
}

struct TranscriptGrader {
    overrides: HashMap<String, String>,
}

impl TranscriptGrader {
    fn from_data(data: &Path, spec_id: &str) -> Result<Self, CoreError> {
        let path = data.join("runner-scores").join(format!("{spec_id}.json"));
        if !path.is_file() {
            return Ok(Self {
                overrides: HashMap::new(),
            });
        }
        let text = fs::read_to_string(&path)
            .map_err(|e| CoreError::Io(format!("{}: {e}", path.display())))?;
        let overrides: HashMap<String, String> = serde_json::from_str(&text)
            .map_err(|e| CoreError::Parse(format!("{}: {e}", path.display())))?;
        Ok(Self { overrides })
    }
}

impl Grader for TranscriptGrader {
    fn grade(
        &self,
        _spec: &Spec,
        run: &RunState,
        scorer: &Scorer,
    ) -> Result<(String, f64), CoreError> {
        if scorer.labels.is_empty() {
            return Err(CoreError::Parse(format!(
                "scorer `{}` has no labels",
                scorer.id
            )));
        }
        let key = format!("{}:{}", run.unit, scorer.id);
        if let Some(wanted) = self
            .overrides
            .get(&key)
            .or_else(|| self.overrides.get(&run.unit))
        {
            if let Some(found) = scorer.labels.iter().find(|l| &l.label == wanted) {
                return Ok((found.label.clone(), found.score));
            }
            return Err(CoreError::Parse(format!(
                "override label `{wanted}` is not in scorer `{}`",
                scorer.id
            )));
        }

        let mut sorted: Vec<(&String, f64)> =
            scorer.labels.iter().map(|l| (&l.label, l.score)).collect();
        sorted.sort_by(|a, b| a.1.total_cmp(&b.1));
        let chosen = if run.halt.is_some() {
            sorted[0]
        } else if !run.failures.is_empty() && sorted.len() >= 3 {
            sorted[sorted.len() / 2]
        } else {
            sorted[sorted.len() - 1]
        };
        Ok((chosen.0.clone(), chosen.1))
    }
}

struct FileSpecProposer {
    data: PathBuf,
}

impl SpecProposer for FileSpecProposer {
    fn open_spec_pr(&self, spec: &Spec, failed: &[ScoreRow]) -> Result<u64, CoreError> {
        let dir = self.data.join("runner-proposals");
        fs::create_dir_all(&dir).map_err(|e| CoreError::Io(format!("{}: {e}", dir.display())))?;
        let pr_num = if let Some(raw) = env::var_os("SWITCHBOARD_SCORE_PR")
            .and_then(|v| v.into_string().ok())
            .filter(|s| !s.trim().is_empty())
        {
            raw.trim()
                .parse::<u64>()
                .map_err(|_| CoreError::Parse(format!("invalid SWITCHBOARD_SCORE_PR `{raw}`")))?
        } else {
            let max_seen = fs::read_dir(&dir)
                .map_err(|e| CoreError::Io(format!("{}: {e}", dir.display())))?
                .filter_map(|e| e.ok()?.file_name().into_string().ok())
                .filter_map(|name| {
                    let stem = name.strip_suffix(".json")?;
                    let (_, num) = stem.rsplit_once("-pr-")?;
                    num.parse::<u64>().ok()
                })
                .max()
                .unwrap_or(0);
            max_seen + 1
        };
        let proposal_path = dir.join(format!("{}-pr-{pr_num}.json", spec.id));
        let payload = json!({
            "spec": spec.id,
            "pr": pr_num,
            "failed": failed,
        });
        let mut bytes = serde_json::to_vec_pretty(&payload)
            .map_err(|e| CoreError::Parse(format!("serialize spec proposal: {e}")))?;
        bytes.push(b'\n');
        write_whole(&proposal_path, &bytes)?;
        Ok(pr_num)
    }
}

fn print_json(value: &Value) {
    if let Ok(text) = serde_json::to_string_pretty(value) {
        println!("{text}");
    }
}

fn usage_err(want_json: bool, message: &str) -> ExitCode {
    if want_json {
        let body = ErrorBody::new(ErrorCode::Usage, message);
        print_json(&json!({ "error": body }));
    }
    eprintln!("{message}");
    ExitCode::from(2)
}

fn core_err(want_json: bool, err: &CoreError) -> ExitCode {
    let body = ErrorBody::from(err);
    if want_json {
        print_json(&json!({ "error": body }));
    }
    eprintln!("{}", body.message);
    ExitCode::from(1)
}
