//! `switchboard waiting <list|answer>` and `switchboard score <sample|list>` (Waves 27, 29, 30).

use std::collections::{BTreeMap, HashMap};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use serde_json::{json, Value};
use switchboard_core::clock::{Clock, SystemClock};
use switchboard_core::error::{CoreError, ErrorBody, ErrorCode};
use switchboard_core::lock::write_whole;
use switchboard_core::runner::score::{
    score_sample_into_store, Grader, ScoreRow, ScoreStore, SpecProposer,
};
use switchboard_core::runner::spec::{self, Scorer, Spec};
use switchboard_core::runner::state::{RunState, StateStore};
use switchboard_core::runner::waiting::{sync_approval_line, RunnerItems};

use super::cli_roadmap::{data_dir, format_utc_date};

const NOT_NOW_EXIT: u8 = 75;

/// Intercept `switchboard waiting <list|answer>` and `switchboard score <sample|list>`.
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
        Some("waiting") if words.get(1).copied() == Some("answer") => {
            if role_missing {
                return Some(usage_err(want_json, "switchboard: --role needs a value"));
            }
            Some(cmd_waiting_answer(&words[2..], want_json))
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

fn state_dir() -> PathBuf {
    env::var_os("SWITCHBOARD_STATE")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(data_dir)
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

fn cmd_waiting_answer(args: &[&str], want_json: bool) -> ExitCode {
    const USAGE: &str = "usage: switchboard waiting answer <id> <choice> [--spec <id|path>] [--run-dir <dir>] [--clone <dir>] [--repo-root <dir>] [--today <YYYY-MM-DD>] [--json]";

    let mut positionals: Vec<&str> = Vec::new();
    let mut spec_arg: Option<&str> = None;
    let mut run_dir_opt: Option<&str> = None;
    let mut clone_opt: Option<&str> = None;
    let mut repo_root: Option<&str> = None;
    let mut today_opt: Option<&str> = None;

    let mut i = 0;
    while i < args.len() {
        match args[i] {
            "--spec" => {
                let Some(val) = args.get(i + 1).copied().filter(|v| !v.starts_with("--")) else {
                    return usage_err(
                        want_json,
                        "switchboard waiting answer: `--spec` needs a value",
                    );
                };
                spec_arg = Some(val);
                i += 2;
                continue;
            }
            "--run-dir" => {
                let Some(val) = args.get(i + 1).copied().filter(|v| !v.starts_with("--")) else {
                    return usage_err(
                        want_json,
                        "switchboard waiting answer: `--run-dir` needs a value",
                    );
                };
                run_dir_opt = Some(val);
                i += 2;
                continue;
            }
            "--clone" => {
                let Some(val) = args.get(i + 1).copied().filter(|v| !v.starts_with("--")) else {
                    return usage_err(
                        want_json,
                        "switchboard waiting answer: `--clone` needs a value",
                    );
                };
                clone_opt = Some(val);
                i += 2;
                continue;
            }
            "--repo-root" => {
                let Some(val) = args.get(i + 1).copied().filter(|v| !v.starts_with("--")) else {
                    return usage_err(
                        want_json,
                        "switchboard waiting answer: `--repo-root` needs a value",
                    );
                };
                repo_root = Some(val);
                i += 2;
                continue;
            }
            "--today" => {
                let Some(val) = args.get(i + 1).copied().filter(|v| !v.starts_with("--")) else {
                    return usage_err(
                        want_json,
                        "switchboard waiting answer: `--today` needs a value",
                    );
                };
                today_opt = Some(val);
                i += 2;
                continue;
            }
            other if other.starts_with('-') => {
                return usage_err(
                    want_json,
                    &format!("switchboard waiting answer: unknown flag `{other}`"),
                );
            }
            other => positionals.push(other),
        }
        i += 1;
    }

    let [id, choice] = positionals.as_slice() else {
        return usage_err(want_json, USAGE);
    };

    let data = data_dir();
    let waiting = RunnerItems::new(&data);
    let all_items = match waiting.load() {
        Ok(list) => list,
        Err(err) => return core_err(want_json, &err),
    };
    let Some(existing) = all_items.iter().find(|item| item.id == *id) else {
        return core_err(
            want_json,
            &CoreError::Parse(format!("no waiting item `{id}`")),
        );
    };
    let spec_ref = spec_arg.unwrap_or(existing.spec.as_str());
    let spec_path = resolve_spec_path(spec_ref, repo_root);
    let loaded_spec = match spec::load(&spec_path) {
        Ok(s) => s,
        Err(err) => return core_err(want_json, &err),
    };

    let now = SystemClock.now();
    if let Some(clone_dir) = clone_opt {
        let date = today_opt
            .map(str::to_string)
            .unwrap_or_else(|| format_utc_date(now));
        if date.len() != 10 {
            return core_err(
                want_json,
                &CoreError::Parse(format!(
                    "invalid approval date `{date}` (expected YYYY-MM-DD)"
                )),
            );
        }
        let target = match existing.step.as_str() {
            "agree-spec" => Some(Path::new(clone_dir).join("SPEC.md")),
            "approve-roadmap" => Some(Path::new(clone_dir).join("ROADMAP.md")),
            _ => None,
        };
        if let Some(path) = target.filter(|p| !p.is_file()) {
            return core_err(
                want_json,
                &CoreError::Io(format!("{}: file not found", path.display())),
            );
        }
    }

    let store_dir = resolve_run_store_dir(&data, &loaded_spec.id, &existing.unit, run_dir_opt);
    let store = StateStore::new(&store_dir);
    let answered = match waiting.answer(&loaded_spec, &store, id, choice, now) {
        Ok(item) => item,
        Err(err) => return core_err(want_json, &err),
    };

    let approval_file = if let Some(clone_dir) = clone_opt {
        let date = today_opt
            .map(str::to_string)
            .unwrap_or_else(|| format_utc_date(now));
        match sync_approval_line(Path::new(clone_dir), &answered, &date) {
            Ok(path) => path,
            Err(err) => return core_err(want_json, &err),
        }
    } else {
        None
    };

    let updated_state_id = match store.load(&loaded_spec.id, &answered.unit) {
        Ok(Some(run)) => Some(run.state),
        Ok(None) => None,
        Err(err) => return core_err(want_json, &err),
    };

    if want_json {
        print_json(&json!({
            "item": answered,
            "state": updated_state_id,
            "approval_file": approval_file.as_ref().map(|p| p.display().to_string()),
        }));
    } else {
        let state_label = updated_state_id.as_deref().unwrap_or("unknown");
        println!("answered {}: {} -> {}", answered.id, choice, state_label);
        if let Some(path) = &approval_file {
            println!("updated {}", path.display());
        }
    }
    ExitCode::SUCCESS
}

fn resolve_run_store_dir(
    data: &Path,
    spec_id: &str,
    unit: &str,
    run_dir_opt: Option<&str>,
) -> PathBuf {
    if let Some(dir) = run_dir_opt {
        return PathBuf::from(dir);
    }
    let candidates = [
        data.join("runner").join(spec_id),
        data.join("runner"),
        data.to_path_buf(),
    ];
    for dir in &candidates {
        if matches!(StateStore::new(dir).load(spec_id, unit), Ok(Some(_))) {
            return dir.clone();
        }
    }
    let spec_runner = data.join("runner").join(spec_id);
    if spec_runner.is_dir() {
        spec_runner
    } else {
        data.join("runner")
    }
}

fn cmd_score(args: &[&str], want_json: bool) -> ExitCode {
    let Some(sub) = args.first().copied() else {
        return usage_err(
            want_json,
            "usage: switchboard score <sample|list> [--spec <id|path>] [--json]",
        );
    };
    match sub {
        "sample" => cmd_score_sample(&args[1..], want_json),
        "list" => cmd_score_list(&args[1..], want_json),
        other => usage_err(
            want_json,
            &format!(
                "switchboard score: unknown subcommand `{other}` (expected `sample` or `list`)"
            ),
        ),
    }
}

fn cmd_score_sample(rest: &[&str], want_json: bool) -> ExitCode {
    let mut spec_arg: Option<&str> = None;
    let mut repo_root: Option<&str> = None;
    let mut rescore = false;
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
            "--rescore" => rescore = true,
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
        i += 1;
    }

    let Some(spec_arg) = spec_arg else {
        return usage_err(
            want_json,
            "usage: switchboard score sample --spec <id|path> [--repo-root <dir>] [--rescore] [--json]",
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
    let score_store = ScoreStore::new(&state_dir());

    let report = match score_sample_into_store(
        &loaded_spec,
        &runs,
        &grader,
        &proposer,
        &waiting,
        &score_store,
        rescore,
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
            "ledger": score_store.path().display().to_string(),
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

fn cmd_score_list(rest: &[&str], want_json: bool) -> ExitCode {
    let mut spec_filter: Option<&str> = None;
    let mut failed_only = false;
    let mut i = 0;
    while i < rest.len() {
        match rest[i] {
            "--spec" => {
                let Some(val) = rest.get(i + 1).copied().filter(|v| !v.starts_with("--")) else {
                    return usage_err(want_json, "switchboard score list: `--spec` needs a value");
                };
                spec_filter = Some(val);
                i += 2;
                continue;
            }
            "--failed-only" => failed_only = true,
            other if other.starts_with('-') => {
                return usage_err(
                    want_json,
                    &format!("switchboard score list: unknown flag `{other}`"),
                );
            }
            other => {
                return usage_err(
                    want_json,
                    &format!("switchboard score list: unexpected argument `{other}`"),
                );
            }
        }
        i += 1;
    }

    let score_store = ScoreStore::new(&state_dir());
    let all_rows = match score_store.read_all() {
        Ok(rows) => rows,
        Err(err) => return core_err(want_json, &err),
    };

    let wanted_stem = spec_filter.map(|s| {
        Path::new(s)
            .file_stem()
            .and_then(|st| st.to_str())
            .unwrap_or(s)
    });
    let rows: Vec<ScoreRow> = all_rows
        .into_iter()
        .filter(|row| {
            if let (Some(exact), Some(stem)) = (spec_filter, wanted_stem) {
                if row.spec != exact && row.spec != stem {
                    return false;
                }
            }
            !(failed_only && row.passed)
        })
        .collect();

    if want_json {
        print_json(&json!({
            "scores": rows,
            "count": rows.len(),
        }));
    } else if rows.is_empty() {
        println!("no scores recorded");
    } else {
        for row in &rows {
            let status = if row.passed { "pass" } else { "fail" };
            println!(
                "{} | {} | {} | {} | {} | {}",
                row.unit, row.spec, row.scorer, row.label, row.score, status
            );
        }
    }
    ExitCode::SUCCESS
}

pub(crate) fn resolve_spec_path(spec_arg: &str, repo_root_opt: Option<&str>) -> PathBuf {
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

pub(crate) fn load_runs_for_spec(data: &Path, spec_id: &str) -> Result<Vec<RunState>, CoreError> {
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
