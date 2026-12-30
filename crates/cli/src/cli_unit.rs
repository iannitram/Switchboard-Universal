//! `switchboard unit <frontier | next | claim | release | job | red-check | codemap-check | open-pr | resolve>` (Waves 24–25).

use std::collections::BTreeSet;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use switchboard_core::clock::SystemClock;
use switchboard_core::error::{CoreError, ErrorBody, ErrorCode};
use switchboard_core::github::snapshot::{Issue, PullRequest, RepoSnapshot, SnapshotStore};
use switchboard_core::lock::write_whole;
use switchboard_core::roadmap::graph::{self, Size};
use switchboard_core::rules;
use switchboard_core::sky::codemap::{self, Touched};
use switchboard_core::unit::claim::{
    self, Activity, ClaimError, Mirror, Outcome, Store, NOT_NOW_EXIT, STALE_LIMIT,
};
use switchboard_core::unit::frontier::{self, Inputs, EMPTY_EXIT};
use switchboard_core::unit::job::{self, NodeSpec};
use switchboard_core::unit::land::{self, Forge, Git, Pr, RECORD_MARK};
use switchboard_core::unit::proof;

use super::cli_roadmap::{data_dir, dev_root, label_value, parse_blocked_by_from_bodies};

const MAX_BRIEF_BYTES: usize = 24_000;
static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

const VALUED_FLAGS: &[&str] = &[
    "--machine",
    "--clone",
    "--base-sha",
    "--reason",
    "--stale-hours",
    "--token",
    "--lane",
    "--out",
    "--branch",
    "--cmd",
    "--expect-text",
    "--range",
    "--node",
    "--card",
    "--base",
    "--pr",
    "--answer-file",
    "--state-remote",
];

const BOOL_FLAGS: &[&str] = &["--no-codemap"];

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
    if words.first().copied() != Some("unit") {
        return None;
    }
    if role_missing {
        return Some(usage_err(want_json, "switchboard: --role needs a value"));
    }
    let rest = &words[1..];
    let Some(sub) = rest.first().copied() else {
        return Some(usage_err(
            want_json,
            "usage: switchboard unit <frontier|next|claim|release|job|red-check|codemap-check|open-pr|resolve> ...",
        ));
    };
    let sub_args = &rest[1..];
    if let Err(msg) = check_valued_flags(sub_args) {
        return Some(usage_err(
            want_json,
            &format!("switchboard unit {sub}: {msg}"),
        ));
    }
    Some(match sub {
        "frontier" => cmd_frontier(sub_args, want_json),
        "next" => cmd_next(sub_args, want_json),
        "claim" => cmd_claim(sub_args, want_json),
        "release" => cmd_release(sub_args, want_json),
        "job" => cmd_job(sub_args, want_json),
        "red-check" => cmd_red_check(sub_args, want_json),
        "codemap-check" => cmd_codemap_check(sub_args, want_json),
        "open-pr" => cmd_open_pr(sub_args, want_json),
        "resolve" => cmd_resolve(sub_args, want_json),
        other => usage_err(
            want_json,
            &format!("switchboard unit: unknown subcommand `{other}`"),
        ),
    })
}

fn check_valued_flags(args: &[&str]) -> Result<(), String> {
    let mut i = 0;
    while i < args.len() {
        let arg = args[i];
        if arg == "--" {
            break;
        }
        if VALUED_FLAGS.contains(&arg) {
            let Some(next) = args.get(i + 1).copied() else {
                return Err(format!("flag `{arg}` requires a value"));
            };
            if next.starts_with("--") {
                return Err(format!("flag `{arg}` requires a value, got `{next}`"));
            }
            i += 2;
            continue;
        }
        if BOOL_FLAGS.contains(&arg) {
            i += 1;
            continue;
        }
        if arg.starts_with('-') {
            return Err(format!("unknown flag `{arg}`"));
        }
        i += 1;
    }
    Ok(())
}

fn flag_value<'a>(args: &'a [&'a str], name: &str) -> Option<&'a str> {
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--" {
            break;
        }
        if args[i] == name {
            return args.get(i + 1).copied();
        }
        if VALUED_FLAGS.contains(&args[i]) {
            i += 2;
            continue;
        }
        i += 1;
    }
    None
}

fn has_flag(args: &[&str], name: &str) -> bool {
    for &a in args {
        if a == "--" {
            break;
        }
        if a == name {
            return true;
        }
    }
    false
}

fn positional<'a>(args: &'a [&'a str]) -> Vec<&'a str> {
    let mut out = Vec::new();
    let mut i = 0;
    let mut after_sep = false;
    while i < args.len() {
        let a = args[i];
        if !after_sep && a == "--" {
            after_sep = true;
            i += 1;
            continue;
        }
        if !after_sep && VALUED_FLAGS.contains(&a) {
            i += 2;
            continue;
        }
        if !after_sep && BOOL_FLAGS.contains(&a) {
            i += 1;
            continue;
        }
        out.push(a);
        i += 1;
    }
    out
}

pub(crate) fn parse_repo_issue(target: &str) -> Result<(&str, u64), String> {
    let (repo, num_s) = target
        .split_once('#')
        .ok_or_else(|| format!("expected `<owner/name>#<issue>`, got `{target}`"))?;
    let Some((owner, name)) = repo.split_once('/') else {
        return Err(format!("invalid repo `{repo}` in `{target}`"));
    };
    if owner.is_empty() || name.is_empty() || name.contains('/') {
        return Err(format!("invalid repo `{repo}` in `{target}`"));
    }
    let issue: u64 = num_s
        .parse()
        .map_err(|_| format!("invalid issue number `{num_s}` in `{target}`"))?;
    if issue == 0 {
        return Err(format!("issue number must be >= 1 in `{target}`"));
    }
    Ok((repo, issue))
}

pub(crate) fn parse_two_dot_range(range: &str) -> Result<(&str, &str), String> {
    if range.starts_with('-') {
        return Err(format!(
            "invalid `--range` `{range}`: must not start with `-`"
        ));
    }
    if range.contains("...") {
        return Err(format!(
            "invalid `--range` `{range}`: use two-dot `base..head` syntax"
        ));
    }
    let (base, head) = range
        .split_once("..")
        .ok_or_else(|| format!("invalid `--range` `{range}`: expected `base..head`"))?;
    if base.is_empty() || head.is_empty() || base.starts_with('-') || head.starts_with('-') {
        return Err(format!(
            "invalid `--range` `{range}`: invalid revision endpoint"
        ));
    }
    Ok((base, head))
}

pub(crate) fn resolve_state_remote(explicit: Option<&str>) -> Option<String> {
    if let Some(r) = explicit.filter(|s| !s.trim().is_empty()) {
        return Some(r.to_string());
    }
    if let Ok(r) = env::var("SWITCHBOARD_STATE_REMOTE") {
        if !r.trim().is_empty() {
            return Some(r);
        }
    }
    if let Ok(pipe) = env::var("SWITCHBOARD_PIPELINE") {
        if !pipe.trim().is_empty() && Path::new(&pipe).exists() {
            if let Ok(o) = Command::new("git")
                .args(["-C", &pipe, "rev-parse", "--verify", "fleet-state"])
                .output()
            {
                if o.status.success() {
                    return Some(pipe);
                }
            }
        }
    }
    None
}

pub(crate) fn claim_store(remote: String, data: &Path) -> Store {
    Store {
        remote,
        scratch: data.join("claim-scratch"),
    }
}

fn resolve_clone(repo: &str, clone_opt: Option<&str>) -> PathBuf {
    if let Some(c) = clone_opt {
        return PathBuf::from(c);
    }
    let name = repo.rsplit('/').next().unwrap_or(repo);
    let candidate = dev_root().join(name);
    if candidate.exists() {
        candidate
    } else {
        PathBuf::from(".")
    }
}

fn repo_slug(repo: &str) -> String {
    repo.replace('/', "__")
}

fn is_open_unit_issue(issue: &Issue) -> bool {
    issue.state.eq_ignore_ascii_case("open") && issue.labels.iter().any(|l| l.starts_with("node:"))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct StoredComment {
    body: String,
    author: String,
}

#[derive(Clone)]
pub(crate) struct SnapshotForge {
    pub data: PathBuf,
    pub extra_pr_labels: Vec<String>,
    pub pr_closes: Option<u64>,
}

impl SnapshotForge {
    pub fn new(data: PathBuf) -> Self {
        Self {
            data,
            extra_pr_labels: Vec::new(),
            pr_closes: None,
        }
    }

    fn links_path(&self, repo: &str) -> PathBuf {
        self.data
            .join("links")
            .join(format!("{}.json", repo_slug(repo)))
    }

    fn resolutions_path(&self, repo: &str) -> PathBuf {
        self.data
            .join("resolutions")
            .join(format!("{}.json", repo_slug(repo)))
    }

    fn comments_path(&self, repo: &str, issue: u64) -> PathBuf {
        self.data
            .join("comments")
            .join(format!("{}__{issue}.json", repo_slug(repo)))
    }

    fn running_jobs_path(&self) -> PathBuf {
        self.data.join("running-jobs.json")
    }

    pub fn load_snapshot(&self, repo: &str) -> Result<Option<RepoSnapshot>, CoreError> {
        let store = SnapshotStore::new(&self.data);
        if let Some(snap) = store.load(repo)? {
            return Ok(Some(snap));
        }
        let all = store.load_all()?;
        Ok(all
            .into_iter()
            .find(|s| s.repo == repo || s.repo.rsplit('/').next() == Some(repo)))
    }

    pub fn load_links(&self, repo: &str, issues: &[Issue]) -> Vec<(u64, u64)> {
        let path = self.links_path(repo);
        if path.is_file() {
            if let Ok(raw) = fs::read_to_string(&path) {
                if let Ok(parsed) = serde_json::from_str::<Vec<(u64, u64)>>(&raw) {
                    return parsed;
                }
            }
        }
        parse_blocked_by_from_bodies(issues)
    }

    pub fn load_resolved(&self, repo: &str, issues: &[Issue]) -> Vec<u64> {
        let mut resolved: BTreeSet<u64> = fs::read_to_string(self.resolutions_path(repo))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();

        for issue in issues {
            if let Ok(comments) = self.read_comments(repo, issue.number) {
                if comments.iter().any(|c| c.body.contains(RECORD_MARK)) {
                    resolved.insert(issue.number);
                }
            }
        }
        resolved.into_iter().collect()
    }

    fn mark_resolved(&self, repo: &str, issue: u64) -> Result<(), CoreError> {
        let path = self.resolutions_path(repo);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| CoreError::Io(format!("{}: {e}", parent.display())))?;
        }
        let mut resolved: BTreeSet<u64> = fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        resolved.insert(issue);
        let vec: Vec<u64> = resolved.into_iter().collect();
        let bytes = serde_json::to_vec_pretty(&vec).map_err(|e| CoreError::Parse(e.to_string()))?;
        write_whole(&path, &bytes)
    }

    fn read_comments(&self, repo: &str, issue: u64) -> Result<Vec<StoredComment>, CoreError> {
        let path = self.comments_path(repo, issue);
        match fs::read_to_string(&path) {
            Ok(s) => serde_json::from_str(&s)
                .map_err(|e| CoreError::Parse(format!("{}: {e}", path.display()))),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(e) => Err(CoreError::Io(format!("{}: {e}", path.display()))),
        }
    }

    fn append_comment(&self, repo: &str, issue: u64, body: &str) -> Result<(), CoreError> {
        let path = self.comments_path(repo, issue);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| CoreError::Io(format!("{}: {e}", parent.display())))?;
        }
        let mut comments = self.read_comments(repo, issue)?;
        comments.push(StoredComment {
            body: body.to_string(),
            author: "switchboard".to_string(),
        });
        let bytes =
            serde_json::to_vec_pretty(&comments).map_err(|e| CoreError::Parse(e.to_string()))?;
        write_whole(&path, &bytes)
    }

    fn update_issue<F>(&self, repo: &str, issue: u64, f: F) -> Result<(), CoreError>
    where
        F: FnOnce(&mut Issue),
    {
        let store = SnapshotStore::new(&self.data);
        let _ = store.change(repo, |snap| {
            if let Some(entry) = snap.issues.iter_mut().find(|i| i.number == issue) {
                f(entry);
                return true;
            }
            false
        })?;
        Ok(())
    }

    fn running_jobs(&self) -> Vec<String> {
        fs::read_to_string(self.running_jobs_path())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }
}

impl Mirror for SnapshotForge {
    fn open_blockers(&self, repo: &str, issue: u64) -> Result<Vec<u64>, CoreError> {
        let issues = self
            .load_snapshot(repo)?
            .map(|s| s.issues)
            .unwrap_or_default();
        let links = self.load_links(repo, &issues);
        let resolved: BTreeSet<u64> = self.load_resolved(repo, &issues).into_iter().collect();
        let mut blockers = Vec::new();
        for (target, blocker) in links {
            if target == issue && !resolved.contains(&blocker) && !blockers.contains(&blocker) {
                blockers.push(blocker);
            }
        }
        Ok(blockers)
    }

    fn assign(&self, _repo: &str, _issue: u64, _who: &str) -> Result<(), CoreError> {
        Ok(())
    }

    fn unassign(&self, _repo: &str, _issue: u64, _who: &str) -> Result<(), CoreError> {
        Ok(())
    }

    fn label(&self, repo: &str, issue: u64, label: &str) -> Result<(), CoreError> {
        self.update_issue(repo, issue, |entry| {
            if !entry.labels.iter().any(|l| l == label) {
                entry.labels.push(label.to_string());
            }
        })
    }

    fn unlabel(&self, repo: &str, issue: u64, label: &str) -> Result<(), CoreError> {
        self.update_issue(repo, issue, |entry| {
            entry.labels.retain(|l| l != label);
        })
    }
}

impl Activity for SnapshotForge {
    fn running_job(&self, repo: &str, issue: u64) -> Result<bool, CoreError> {
        let key = format!("{repo}#{issue}");
        Ok(self.running_jobs().iter().any(|j| j == &key))
    }

    fn open_pr(&self, repo: &str, issue: u64) -> Result<bool, CoreError> {
        if let Some(snap) = self.load_snapshot(repo)? {
            return Ok(snap
                .pulls
                .iter()
                .any(|pr| pr.state.eq_ignore_ascii_case("open") && pr.closes.contains(&issue)));
        }
        Ok(false)
    }
}

impl Forge for SnapshotForge {
    fn open_pr(
        &self,
        repo: &str,
        head: &str,
        base: &str,
        title: &str,
        body: &str,
    ) -> Result<u64, CoreError> {
        let store = SnapshotStore::new(&self.data);
        let mut snap = store.load(repo)?.unwrap_or_else(|| RepoSnapshot {
            repo: repo.to_string(),
            ..Default::default()
        });
        let next_num = snap.pulls.iter().map(|p| p.number).max().unwrap_or(0) + 1;
        let closes = match self.pr_closes {
            Some(n) => vec![n],
            None => parse_closes_from_body(body),
        };
        snap.pulls.push(PullRequest {
            number: next_num,
            title: title.to_string(),
            state: "open".to_string(),
            head_sha: format!("{head}-head"),
            head_ref: head.to_string(),
            labels: self.extra_pr_labels.clone(),
            closes,
            verdicts: Vec::new(),
            ci_on_head: format!("base:{base}"),
            draft: false,
        });
        store.save(&snap)?;
        Ok(next_num)
    }

    fn comments(&self, repo: &str, issue: u64) -> Result<Vec<String>, CoreError> {
        Ok(self
            .read_comments(repo, issue)?
            .into_iter()
            .map(|c| c.body)
            .collect())
    }

    fn comment(&self, repo: &str, issue: u64, body: &str) -> Result<(), CoreError> {
        self.append_comment(repo, issue, body)
    }

    fn close(&self, repo: &str, issue: u64) -> Result<(), CoreError> {
        self.update_issue(repo, issue, |entry| {
            entry.state = "closed".to_string();
        })?;
        self.mark_resolved(repo, issue)
    }
}

fn parse_closes_from_body(body: &str) -> Vec<u64> {
    let mut out = Vec::new();
    for line in body.lines() {
        if let Some(rest) = line.trim().strip_prefix("Closes #") {
            let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
            if let Ok(n) = digits.parse::<u64>() {
                if n > 0 && !out.contains(&n) {
                    out.push(n);
                }
            }
        }
    }
    out
}

struct LocalGit {
    clone: PathBuf,
}

impl Git for LocalGit {
    fn touched(&self, base: &str, head: &str) -> Result<Vec<Touched>, CoreError> {
        git_touched(&self.clone, base, head)
    }

    fn show(&self, rev: &str, path: &str) -> Result<String, CoreError> {
        git_show(&self.clone, rev, path)
    }

    fn push(&self, branch: &str) -> Result<(), CoreError> {
        let has_origin = Command::new("git")
            .arg("-C")
            .arg(&self.clone)
            .args(["remote", "get-url", "origin"])
            .output()
            .is_ok_and(|o| o.status.success());
        if !has_origin {
            return Err(CoreError::Io(format!(
                "{}: git remote `origin` is not configured",
                self.clone.display()
            )));
        }
        let out = Command::new("git")
            .arg("-C")
            .arg(&self.clone)
            .args(["push", "origin", branch])
            .output()
            .map_err(|e| CoreError::Io(format!("git push: {e}")))?;
        if !out.status.success() {
            return Err(CoreError::Io(format!(
                "git push origin {branch}: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            )));
        }
        Ok(())
    }
}

fn git_touched(clone: &Path, base: &str, head: &str) -> Result<Vec<Touched>, CoreError> {
    let out = Command::new("git")
        .arg("-C")
        .arg(clone)
        .args(["diff", "--name-status", base, head])
        .output()
        .map_err(|e| CoreError::Io(format!("git diff: {e}")))?;
    if !out.status.success() {
        return Err(CoreError::Io(format!(
            "git diff {base} {head}: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        )));
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let mut touched = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let parts: Vec<&str> = trimmed.split('\t').collect();
        if parts.len() < 2 {
            continue;
        }
        let status = parts[0];
        let path = parts.last().copied().unwrap_or("");
        if !path.is_empty() {
            touched.push(Touched {
                path: path.to_string(),
                added: status.starts_with('A') || status.starts_with('R'),
            });
        }
    }
    Ok(touched)
}

fn git_show(clone: &Path, rev: &str, path: &str) -> Result<String, CoreError> {
    let spec = format!("{rev}:{path}");
    let out = Command::new("git")
        .arg("-C")
        .arg(clone)
        .args(["show", &spec])
        .output()
        .map_err(|e| CoreError::Io(format!("git show: {e}")))?;
    if !out.status.success() {
        return Err(CoreError::Io(format!(
            "git show {spec}: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        )));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn git_head_sha(clone: &Path) -> String {
    Command::new("git")
        .arg("-C")
        .arg(clone)
        .args(["rev-parse", "HEAD"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "HEAD".to_string())
}

struct TmpWorktree {
    clone: PathBuf,
    dir: PathBuf,
}

impl TmpWorktree {
    fn create(clone: &Path, commit_sha: &str) -> Result<Self, CoreError> {
        let dir = unique_temp_dir("sb-redcheck-wt");
        let out = Command::new("git")
            .arg("-C")
            .arg(clone)
            .args(["worktree", "add", "--detach"])
            .arg(&dir)
            .arg(commit_sha)
            .output()
            .map_err(|e| CoreError::Io(format!("git worktree add: {e}")))?;
        if !out.status.success() {
            let _ = fs::remove_dir_all(&dir);
            return Err(CoreError::Io(format!(
                "git worktree add: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            )));
        }
        Ok(Self {
            clone: clone.to_path_buf(),
            dir,
        })
    }
}

impl Drop for TmpWorktree {
    fn drop(&mut self) {
        let _ = Command::new("git")
            .arg("-C")
            .arg(&self.clone)
            .args(["worktree", "remove", "--force"])
            .arg(&self.dir)
            .output();
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn unique_temp_dir(prefix: &str) -> PathBuf {
    let pid = std::process::id();
    let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    env::temp_dir().join(format!("{prefix}-{pid}-{nanos}-{seq}"))
}

// ---- subcommands -------------------------------------------------------------------------

fn cmd_frontier(args: &[&str], want_json: bool) -> ExitCode {
    let pos = positional(args);
    let [repo_arg] = pos.as_slice() else {
        return usage_err(
            want_json,
            "usage: switchboard unit frontier <repo> [--clone <path>] [--state-remote <r>] [--json]",
        );
    };
    let data = data_dir();
    let forge = SnapshotForge::new(data.clone());
    let snap = match forge.load_snapshot(repo_arg) {
        Ok(s) => s,
        Err(e) => return core_err(want_json, &e),
    };
    let full_repo = snap
        .as_ref()
        .map(|s| s.repo.clone())
        .unwrap_or_else(|| (*repo_arg).to_string());
    let issues = snap.map(|s| s.issues).unwrap_or_default();

    let clone = resolve_clone(&full_repo, flag_value(args, "--clone"));
    let roadmap_path = clone.join("ROADMAP.md");
    let roadmap_md = match fs::read_to_string(&roadmap_path) {
        Ok(s) => s,
        Err(e) => {
            return core_err(
                want_json,
                &CoreError::Io(format!("{}: {e}", roadmap_path.display())),
            )
        }
    };
    let graph = match graph::parse(&roadmap_md) {
        Ok(g) => g,
        Err(e) => return core_err(want_json, &e),
    };

    let links = forge.load_links(&full_repo, &issues);
    let resolved = forge.load_resolved(&full_repo, &issues);
    let claimed: Vec<u64> =
        if let Some(remote) = resolve_state_remote(flag_value(args, "--state-remote")) {
            claim_store(remote, &data)
                .list(&full_repo)
                .map(|list| list.into_iter().map(|c| c.issue).collect())
                .unwrap_or_default()
        } else {
            Vec::new()
        };

    let inputs = Inputs {
        graph: &graph,
        issues: &issues,
        links: &links,
        resolved: &resolved,
        claimed: &claimed,
    };
    let ready = frontier::frontier(&inputs);
    let open_units = issues.iter().filter(|i| is_open_unit_issue(i)).count();
    let fog_items = graph.unspecified.len();
    let frontier_nums: Vec<u64> = ready.iter().map(|r| r.number).collect();

    if want_json {
        let units: Vec<Value> = ready
            .iter()
            .map(|r| {
                json!({
                    "number": r.number,
                    "node_id": r.node_id,
                    "unblocks": r.unblocks,
                    "line": r.line,
                })
            })
            .collect();
        print_json(&json!({
            "repo": full_repo,
            "frontier": frontier_nums,
            "units": units,
            "open_units": open_units,
            "fog_items": fog_items,
        }));
    } else if ready.is_empty() {
        println!("{full_repo}: empty frontier (open_units={open_units}, fog_items={fog_items})");
    } else {
        for r in &ready {
            println!(
                "{full_repo}#{} ({}, unblocks={})",
                r.number, r.node_id, r.unblocks
            );
        }
    }

    if ready.is_empty() && open_units > 0 {
        ExitCode::from(EMPTY_EXIT as u8)
    } else {
        ExitCode::SUCCESS
    }
}

fn cmd_next(args: &[&str], want_json: bool) -> ExitCode {
    let pos = positional(args);
    let [repo_arg] = pos.as_slice() else {
        return usage_err(
            want_json,
            "usage: switchboard unit next <repo> [--machine <m>] [--clone <path>] [--state-remote <r>] [--json]",
        );
    };
    let data = data_dir();
    let forge = SnapshotForge::new(data.clone());
    let snap = match forge.load_snapshot(repo_arg) {
        Ok(s) => s,
        Err(e) => return core_err(want_json, &e),
    };
    let full_repo = snap
        .as_ref()
        .map(|s| s.repo.clone())
        .unwrap_or_else(|| (*repo_arg).to_string());
    let issues = snap.map(|s| s.issues).unwrap_or_default();

    let clone = resolve_clone(&full_repo, flag_value(args, "--clone"));
    let roadmap_path = clone.join("ROADMAP.md");
    let roadmap_md = match fs::read_to_string(&roadmap_path) {
        Ok(s) => s,
        Err(e) => {
            return core_err(
                want_json,
                &CoreError::Io(format!("{}: {e}", roadmap_path.display())),
            )
        }
    };
    let graph = match graph::parse(&roadmap_md) {
        Ok(g) => g,
        Err(e) => return core_err(want_json, &e),
    };

    let links = forge.load_links(&full_repo, &issues);
    let resolved = forge.load_resolved(&full_repo, &issues);
    let claimed: Vec<u64> =
        if let Some(remote) = resolve_state_remote(flag_value(args, "--state-remote")) {
            claim_store(remote, &data)
                .list(&full_repo)
                .map(|list| list.into_iter().map(|c| c.issue).collect())
                .unwrap_or_default()
        } else {
            Vec::new()
        };

    let inputs = Inputs {
        graph: &graph,
        issues: &issues,
        links: &links,
        resolved: &resolved,
        claimed: &claimed,
    };
    match frontier::next(&inputs) {
        Some(r) => {
            if want_json {
                print_json(&json!({
                    "repo": full_repo,
                    "unit": r.number,
                    "node_id": r.node_id,
                    "unblocks": r.unblocks,
                }));
            } else {
                println!("{full_repo}#{} ({})", r.number, r.node_id);
            }
            ExitCode::SUCCESS
        }
        None => {
            if want_json {
                print_json(&json!({
                    "repo": full_repo,
                    "unit": Value::Null,
                }));
            }
            ExitCode::from(EMPTY_EXIT as u8)
        }
    }
}

fn cmd_claim(args: &[&str], want_json: bool) -> ExitCode {
    if env::current_dir()
        .ok()
        .as_deref()
        .is_none_or(rules::is_job_worktree)
    {
        return code_err(
            want_json,
            ErrorCode::InJobWorktree,
            "switchboard unit claim: refused in a job worktree",
            1,
        );
    }
    let pos = positional(args);
    let [target] = pos.as_slice() else {
        return usage_err(
            want_json,
            "usage: switchboard unit claim <repo>#<issue> --machine <machine> [--base-sha <sha>] [--clone <path>] [--state-remote <r>] [--json]",
        );
    };
    let (repo, issue) = match parse_repo_issue(target) {
        Ok(pair) => pair,
        Err(msg) => return usage_err(want_json, &format!("switchboard unit claim: {msg}")),
    };
    let Some(machine) = flag_value(args, "--machine") else {
        return usage_err(want_json, "switchboard unit claim: `--machine` is required");
    };
    let Some(remote) = resolve_state_remote(flag_value(args, "--state-remote")) else {
        return code_err(
            want_json,
            ErrorCode::SettingMissing,
            "switchboard unit claim: set SWITCHBOARD_STATE_REMOTE or --state-remote",
            1,
        );
    };
    let data = data_dir();
    let store = claim_store(remote, &data);
    let mirror = SnapshotForge::new(data);
    let base_sha = match flag_value(args, "--base-sha") {
        Some(s) => s.to_string(),
        None => {
            let clone = resolve_clone(repo, flag_value(args, "--clone"));
            git_head_sha(&clone)
        }
    };

    match claim::claim(
        &store,
        &mirror,
        &SystemClock,
        repo,
        issue,
        machine,
        &base_sha,
    ) {
        Ok(Outcome::Claimed(c)) => {
            if want_json {
                print_json(&json!({
                    "unit": c.unit,
                    "claimed_by": c.machine,
                    "machine": c.machine,
                    "token": c.token,
                    "claimed_at": c.claimed_at,
                    "base_sha": c.base_sha,
                }));
            } else {
                println!("claimed {} for {}", c.unit, c.machine);
            }
            ExitCode::SUCCESS
        }
        Ok(Outcome::Taken) => {
            if want_json {
                print_json(&json!({
                    "unit": target,
                    "claimed_by": Value::Null,
                    "reason": "taken",
                }));
            }
            ExitCode::from(NOT_NOW_EXIT as u8)
        }
        Ok(Outcome::Blocked(blockers)) => {
            if want_json {
                print_json(&json!({
                    "unit": target,
                    "claimed_by": Value::Null,
                    "reason": "blocked",
                    "blockers": blockers,
                }));
            }
            ExitCode::from(NOT_NOW_EXIT as u8)
        }
        Err(ClaimError::Acquisition(err)) => core_err(want_json, &err),
        Err(other) => code_err(want_json, ErrorCode::Refused, &other.to_string(), 1),
    }
}

fn cmd_release(args: &[&str], want_json: bool) -> ExitCode {
    let pos = positional(args);
    let [target] = pos.as_slice() else {
        return usage_err(
            want_json,
            "usage: switchboard unit release <repo>#<issue> [--reason <wait|leave|split>] [--token <tok>] [--json] | switchboard unit release <repo> --stale-hours <hours> [--json]",
        );
    };

    if !target.contains('#') {
        // Reap stale claims across <repo>.
        let stale_secs: i64 = match flag_value(args, "--stale-hours") {
            None => STALE_LIMIT,
            Some(raw) => {
                let Ok(hrs) = raw.parse::<f64>() else {
                    return usage_err(
                        want_json,
                        &format!(
                            "switchboard unit release: invalid `--stale-hours` `{raw}`: expected finite number >= 0"
                        ),
                    );
                };
                let secs = hrs * 3600.0;
                if !hrs.is_finite() || hrs < 0.0 || !secs.is_finite() || secs > (i64::MAX as f64) {
                    return usage_err(
                        want_json,
                        &format!(
                            "switchboard unit release: invalid `--stale-hours` `{raw}`: expected finite number >= 0"
                        ),
                    );
                }
                secs.round() as i64
            }
        };
        let Some(remote) = resolve_state_remote(flag_value(args, "--state-remote")) else {
            return code_err(
                want_json,
                ErrorCode::SettingMissing,
                "switchboard unit release: set SWITCHBOARD_STATE_REMOTE or --state-remote",
                1,
            );
        };
        let data = data_dir();
        let store = claim_store(remote, &data);
        let forge = SnapshotForge::new(data);
        let released = match claim::reap(&store, &forge, &forge, &SystemClock, target, stale_secs) {
            Ok(r) => r,
            Err(e) => return core_err(want_json, &e),
        };
        if want_json {
            print_json(&json!({
                "repo": target,
                "released": released,
            }));
        } else {
            println!("{target}: released {} stale claim(s)", released.len());
        }
        if released.is_empty() {
            return ExitCode::from(NOT_NOW_EXIT as u8);
        }
        return ExitCode::SUCCESS;
    }

    let (repo, issue) = match parse_repo_issue(target) {
        Ok(pair) => pair,
        Err(msg) => return usage_err(want_json, &format!("switchboard unit release: {msg}")),
    };
    let reason = flag_value(args, "--reason");
    if let Some(r) = reason {
        if !matches!(r, "wait" | "leave" | "split") {
            return usage_err(
                want_json,
                &format!(
                    "switchboard unit release: invalid `--reason` `{r}` (expected wait, leave, or split)"
                ),
            );
        }
    }
    if reason == Some("split") {
        if want_json {
            print_json(&json!({
                "unit": target,
                "released": false,
                "needs": "split",
            }));
        } else {
            eprintln!("{target}: kept claim; unit needs split");
        }
        return ExitCode::from(1);
    }

    let Some(remote) = resolve_state_remote(flag_value(args, "--state-remote")) else {
        return code_err(
            want_json,
            ErrorCode::SettingMissing,
            "switchboard unit release: set SWITCHBOARD_STATE_REMOTE or --state-remote",
            1,
        );
    };
    let data = data_dir();
    let store = claim_store(remote, &data);
    let mirror = SnapshotForge::new(data);
    let token = match flag_value(args, "--token") {
        Some(t) => Some(t.to_string()),
        None => match store.existing(repo, issue) {
            Ok(opt) => opt.map(|c| c.token),
            Err(e) => return core_err(want_json, &e),
        },
    };
    let released = match token {
        Some(tok) => match claim::release(&store, &mirror, repo, issue, &tok) {
            Ok(done) => done,
            Err(e) => return core_err(want_json, &e),
        },
        None => false,
    };
    if want_json {
        print_json(&json!({
            "unit": target,
            "released": released,
            "reason": reason,
        }));
    } else {
        println!("{target}: released={released}");
    }
    ExitCode::SUCCESS
}

fn cmd_job(args: &[&str], want_json: bool) -> ExitCode {
    let pos = positional(args);
    let [target] = pos.as_slice() else {
        return usage_err(
            want_json,
            "usage: switchboard unit job <repo>#<issue> --lane <lane> --out <job_dir> [--clone <path>] [--node <id>] [--state-remote <r>] [--json]",
        );
    };
    let (repo, issue) = match parse_repo_issue(target) {
        Ok(pair) => pair,
        Err(msg) => return usage_err(want_json, &format!("switchboard unit job: {msg}")),
    };
    let Some(lane) = flag_value(args, "--lane") else {
        return usage_err(want_json, "switchboard unit job: `--lane` is required");
    };
    let Some(out_dir_raw) = flag_value(args, "--out") else {
        return usage_err(want_json, "switchboard unit job: `--out` is required");
    };
    let Some(remote) = resolve_state_remote(flag_value(args, "--state-remote")) else {
        return code_err(
            want_json,
            ErrorCode::SettingMissing,
            "switchboard unit job: set SWITCHBOARD_STATE_REMOTE or --state-remote",
            1,
        );
    };

    let data = data_dir();
    let forge = SnapshotForge::new(data.clone());
    let snap = match forge.load_snapshot(repo) {
        Ok(s) => s,
        Err(e) => return core_err(want_json, &e),
    };
    let node_id = match flag_value(args, "--node") {
        Some(n) => n.to_string(),
        None => {
            let found = snap
                .as_ref()
                .and_then(|s| s.issues.iter().find(|i| i.number == issue))
                .and_then(|i| label_value(&i.labels, "node:"));
            let Some(n) = found else {
                return code_err(
                    want_json,
                    ErrorCode::NotFound,
                    &format!("no `node:<id>` label found for `{target}`"),
                    1,
                );
            };
            n
        }
    };

    let clone = resolve_clone(repo, flag_value(args, "--clone"));
    let roadmap_path = clone.join("ROADMAP.md");
    let roadmap_md = match fs::read_to_string(&roadmap_path) {
        Ok(s) => s,
        Err(e) => {
            return core_err(
                want_json,
                &CoreError::Io(format!("{}: {e}", roadmap_path.display())),
            )
        }
    };
    let graph = match graph::parse(&roadmap_md) {
        Ok(g) => g,
        Err(e) => return core_err(want_json, &e),
    };
    let size = graph
        .nodes
        .iter()
        .find(|n| n.id == node_id)
        .map(|n| n.size)
        .unwrap_or(Size::Medium);
    let node_spec = match job::read_node(&clone, &node_id) {
        Ok(s) => s,
        Err(e) => return core_err(want_json, &e),
    };
    let codemap_path = clone.join("docs").join("code-map.md");
    let codemap_md = match fs::read_to_string(&codemap_path) {
        Ok(s) => s,
        Err(e) => {
            return core_err(
                want_json,
                &CoreError::Io(format!("{}: {e}", codemap_path.display())),
            )
        }
    };
    let store = claim_store(remote, &data);
    let active_claim = match store.existing(repo, issue) {
        Ok(c) => c,
        Err(e) => return core_err(want_json, &e),
    };
    let mut built = match job::build(&node_spec, size, active_claim.as_ref(), repo, &codemap_md) {
        Ok(b) => b,
        Err(e) => return core_err(want_json, &e),
    };
    if let Some(obj) = built.json.as_object_mut() {
        obj.insert("lane".into(), json!(lane));
        obj.insert("open_pr".into(), json!(false));
    }

    let repo_name = repo.rsplit('/').next().unwrap_or(repo);
    let effective_dev_root = if clone.file_name().and_then(|n| n.to_str()) == Some(repo_name) {
        clone
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(dev_root)
    } else {
        dev_root()
    };
    let out_dir = Path::new(out_dir_raw);
    let job_file = match job::write(&built, out_dir, &effective_dev_root) {
        Ok(p) => p,
        Err(e) => return core_err(want_json, &e),
    };
    let job_id = built.json["id"].as_str().unwrap_or("").to_string();
    let brief_path = out_dir.join(format!("{job_id}.md"));
    let brief_bytes = fs::metadata(&brief_path)
        .map(|m| m.len() as usize)
        .unwrap_or(built.brief.len());
    if brief_bytes > MAX_BRIEF_BYTES {
        return code_err(
            want_json,
            ErrorCode::Refused,
            &format!("unit job brief is {brief_bytes} bytes (max {MAX_BRIEF_BYTES})"),
            1,
        );
    }

    if want_json {
        print_json(&json!({
            "id": job_id,
            "job_file": job_file,
            "brief_bytes": brief_bytes,
            "lane": lane,
        }));
    } else {
        println!("wrote {}", job_file.display());
    }
    ExitCode::SUCCESS
}

fn cmd_red_check(args: &[&str], want_json: bool) -> ExitCode {
    let pos = positional(args);
    let [clone_raw] = pos.as_slice() else {
        return usage_err(
            want_json,
            "usage: switchboard unit red-check <clone> [--branch <branch>] --cmd <test_cmd> [--expect-text <sig>] [--json]",
        );
    };
    let Some(test_cmd) = flag_value(args, "--cmd") else {
        return usage_err(want_json, "switchboard unit red-check: `--cmd` is required");
    };
    let clone = Path::new(clone_raw);
    if !clone.is_dir() {
        return core_err(
            want_json,
            &CoreError::Io(format!("{}: directory does not exist", clone.display())),
        );
    }

    let _wt_guard: Option<TmpWorktree>;
    let run_dir: PathBuf = if let Some(br) = flag_value(args, "--branch") {
        let rev_spec = format!("{br}^{{commit}}");
        let out = match Command::new("git")
            .arg("-C")
            .arg(clone)
            .args(["rev-parse", "--verify", "--end-of-options", &rev_spec])
            .output()
        {
            Ok(o) => o,
            Err(e) => return core_err(want_json, &CoreError::Io(format!("git rev-parse: {e}"))),
        };
        if !out.status.success() {
            return code_err(
                want_json,
                ErrorCode::Refused,
                &format!(
                    "unknown branch or commit `{br}`: {}",
                    String::from_utf8_lossy(&out.stderr).trim()
                ),
                1,
            );
        }
        let commit_sha = String::from_utf8_lossy(&out.stdout).trim().to_string();
        let wt = match TmpWorktree::create(clone, &commit_sha) {
            Ok(w) => w,
            Err(e) => return core_err(want_json, &e),
        };
        let p = wt.dir.clone();
        _wt_guard = Some(wt);
        p
    } else {
        _wt_guard = None;
        clone.to_path_buf()
    };

    let output = match Command::new("sh")
        .arg("-c")
        .arg(test_cmd)
        .current_dir(&run_dir)
        .output()
    {
        Ok(o) => o,
        Err(e) => return core_err(want_json, &CoreError::Io(format!("{test_cmd}: {e}"))),
    };

    let mut combined = String::from_utf8_lossy(&output.stdout).into_owned();
    combined.push_str(&String::from_utf8_lossy(&output.stderr));
    let exit_code = output.status.code();

    let verdict_red = if combined.contains("test result:") {
        proof::red_check(exit_code, &combined).is_red()
    } else {
        exit_code.is_some_and(|c| c != 0)
    };
    let expect_text = flag_value(args, "--expect-text");
    let matched_text = expect_text.is_none_or(|sig| combined.contains(sig));
    let is_red = verdict_red && matched_text;

    if want_json {
        print_json(&json!({
            "red": is_red,
            "exit_code": exit_code,
            "matched_text": matched_text,
        }));
    } else if is_red {
        println!("red-check: RED (exit={exit_code:?})");
    } else {
        eprintln!("red-check: NOT red (exit={exit_code:?}, matched_text={matched_text})");
    }

    if is_red {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}

fn cmd_codemap_check(args: &[&str], want_json: bool) -> ExitCode {
    let pos = positional(args);
    let [clone_raw] = pos.as_slice() else {
        return usage_err(
            want_json,
            "usage: switchboard unit codemap-check <clone> --range <base>..<head> --node <node_id> [--json]",
        );
    };
    let Some(range_raw) = flag_value(args, "--range") else {
        return usage_err(
            want_json,
            "switchboard unit codemap-check: `--range` is required",
        );
    };
    let (base, head) = match parse_two_dot_range(range_raw) {
        Ok(pair) => pair,
        Err(msg) => return usage_err(want_json, &format!("switchboard unit codemap-check: {msg}")),
    };
    let Some(node_id) = flag_value(args, "--node") else {
        return usage_err(
            want_json,
            "switchboard unit codemap-check: `--node` is required",
        );
    };

    let clone = Path::new(clone_raw);
    let touched = match git_touched(clone, base, head) {
        Ok(t) => t,
        Err(e) => return core_err(want_json, &e),
    };
    let base_md = match git_show(clone, base, "docs/code-map.md") {
        Ok(s) => s,
        Err(e) => return core_err(want_json, &e),
    };
    let head_md = match git_show(clone, head, "docs/code-map.md") {
        Ok(s) => s,
        Err(e) => return core_err(want_json, &e),
    };

    let findings = codemap::check_modules(node_id, &touched, &base_md, &head_md);
    let mut unmapped: Vec<String> = Vec::new();
    let mut stale: Vec<String> = Vec::new();
    let mut findings_json: Vec<Value> = Vec::new();
    for f in &findings {
        if f.check == "no_modules_line" {
            unmapped.push(f.path.clone());
        } else {
            stale.push(f.path.clone());
        }
        findings_json.push(json!({
            "check": f.check,
            "path": f.path,
            "message": f.message,
        }));
    }

    if want_json {
        print_json(&json!({
            "ok": findings.is_empty(),
            "stale": stale,
            "unmapped": unmapped,
            "findings": findings_json,
        }));
    } else if findings.is_empty() {
        println!("codemap-check: ok");
    } else {
        for f in &findings {
            eprintln!("{} [{}]: {}", f.path, f.check, f.message);
        }
    }

    if findings.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}

fn cmd_open_pr(args: &[&str], want_json: bool) -> ExitCode {
    let pos = positional(args);
    let [target] = pos.as_slice() else {
        return usage_err(
            want_json,
            "usage: switchboard unit open-pr <repo>#<issue> --card <card.json> [--clone <path>] [--base <branch>] [--node <id>] [--no-codemap] [--json]",
        );
    };
    let (repo, issue) = match parse_repo_issue(target) {
        Ok(pair) => pair,
        Err(msg) => return usage_err(want_json, &format!("switchboard unit open-pr: {msg}")),
    };
    let Some(card_path_raw) = flag_value(args, "--card") else {
        return usage_err(want_json, "switchboard unit open-pr: `--card` is required");
    };
    let card_text = match fs::read_to_string(card_path_raw) {
        Ok(s) => s,
        Err(e) => return core_err(want_json, &CoreError::Io(format!("{card_path_raw}: {e}"))),
    };
    let done_card: Value = match serde_json::from_str(&card_text) {
        Ok(v) => v,
        Err(e) => {
            return core_err(
                want_json,
                &CoreError::Parse(format!("{card_path_raw}: {e}")),
            )
        }
    };
    let Some(head) = done_card
        .get("branch")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
    else {
        return core_err(
            want_json,
            &CoreError::Parse("done card is missing non-empty `branch`".to_string()),
        );
    };
    let base = flag_value(args, "--base").unwrap_or("main");
    let clone = resolve_clone(repo, flag_value(args, "--clone"));
    let data = data_dir();

    let mut pr_labels = Vec::new();
    if let Some(m) = done_card
        .get("machine")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
    {
        pr_labels.push(format!("by:{m}"));
    }
    if let Some(m) = done_card
        .get("model")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
    {
        pr_labels.push(format!("model:{m}"));
    }
    let mut forge = SnapshotForge::new(data);
    forge.extra_pr_labels = pr_labels;
    forge.pr_closes = Some(issue);

    let snap = match forge.load_snapshot(repo) {
        Ok(s) => s,
        Err(e) => return core_err(want_json, &e),
    };
    let issue_node = flag_value(args, "--node").map(str::to_string).or_else(|| {
        snap.as_ref()
            .and_then(|s| s.issues.iter().find(|i| i.number == issue))
            .and_then(|i| label_value(&i.labels, "node:"))
    });
    let skip_codemap = has_flag(args, "--no-codemap") || issue_node.is_none();

    let git = LocalGit {
        clone: clone.clone(),
    };

    let pr_num = if let Some(node_id) = issue_node {
        let node_spec = match job::read_node(&clone, &node_id) {
            Ok(n) => n,
            Err(e) => return core_err(want_json, &e),
        };
        if skip_codemap {
            let body = match land::pr_body(issue, &node_spec, &done_card) {
                Ok(b) => b,
                Err(e) => return core_err(want_json, &e),
            };
            if let Err(e) = git.push(head) {
                return core_err(want_json, &e);
            }
            let title = format!("Build {} (#{issue})", node_spec.id);
            match Forge::open_pr(&forge, repo, head, base, &title, &body) {
                Ok(n) => n,
                Err(e) => return core_err(want_json, &e),
            }
        } else {
            let pr = Pr {
                repo,
                issue,
                node: &node_spec,
                base,
                head,
                done_card: &done_card,
            };
            match land::open_pr(&pr, &git, &forge) {
                Ok(n) => n,
                Err(e) => return core_err(want_json, &e),
            }
        }
    } else {
        // Non-roadmap issue (such as bug-loop): build synthetic verify list from card checks.
        let verify: Vec<Value> = done_card
            .get("checks")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(|c| {
                        let name = c.get("name")?.as_str()?;
                        let cmd = c.get("cmd").and_then(Value::as_str).unwrap_or(name);
                        Some(json!({ "name": name, "cmd": cmd }))
                    })
                    .collect()
            })
            .unwrap_or_default();
        let synthetic = NodeSpec {
            id: format!("bug-{issue}"),
            what: String::new(),
            expectations: Vec::new(),
            files_allowed: Vec::new(),
            test_files: Vec::new(),
            verify,
            code_map_entries: Vec::new(),
        };
        let body = match land::pr_body(issue, &synthetic, &done_card) {
            Ok(b) => b,
            Err(e) => return core_err(want_json, &e),
        };
        if let Err(e) = git.push(head) {
            return core_err(want_json, &e);
        }
        let title = format!("Fix #{issue}");
        match Forge::open_pr(&forge, repo, head, base, &title, &body) {
            Ok(n) => n,
            Err(e) => return core_err(want_json, &e),
        }
    };

    if want_json {
        print_json(&json!({
            "repo": repo,
            "issue": issue,
            "pr": pr_num,
            "head": head,
            "base": base,
        }));
    } else {
        println!("opened {repo}#{pr_num}");
    }
    ExitCode::SUCCESS
}

fn cmd_resolve(args: &[&str], want_json: bool) -> ExitCode {
    let pos = positional(args);
    let [target] = pos.as_slice() else {
        return usage_err(
            want_json,
            "usage: switchboard unit resolve <repo>#<issue> (--pr <pr> | --answer-file <path>) [--token <tok>] [--node <id>] [--state-remote <r>] [--json]",
        );
    };
    let (repo, issue) = match parse_repo_issue(target) {
        Ok(pair) => pair,
        Err(msg) => return usage_err(want_json, &format!("switchboard unit resolve: {msg}")),
    };

    let pr_opt: Option<u64> = match flag_value(args, "--pr") {
        None => None,
        Some(raw) => {
            let Ok(n) = raw.parse::<u64>() else {
                return usage_err(
                    want_json,
                    &format!(
                        "switchboard unit resolve: invalid `--pr` `{raw}`: expected positive integer"
                    ),
                );
            };
            if n == 0 {
                return usage_err(
                    want_json,
                    "switchboard unit resolve: invalid `--pr` `0`: PR numbers start at 1",
                );
            }
            Some(n)
        }
    };
    let answer_file = flag_value(args, "--answer-file");
    if pr_opt.is_some() == answer_file.is_some() {
        return usage_err(
            want_json,
            "switchboard unit resolve: pass exactly one of `--pr <pr>` or `--answer-file <path>`",
        );
    }

    let Some(remote) = resolve_state_remote(flag_value(args, "--state-remote")) else {
        return code_err(
            want_json,
            ErrorCode::SettingMissing,
            "switchboard unit resolve: set SWITCHBOARD_STATE_REMOTE or --state-remote",
            1,
        );
    };
    let data = data_dir();
    let store = claim_store(remote, &data);
    let forge = SnapshotForge::new(data);

    let snap = match forge.load_snapshot(repo) {
        Ok(s) => s,
        Err(e) => return core_err(want_json, &e),
    };
    let node_id = flag_value(args, "--node")
        .map(str::to_string)
        .or_else(|| {
            snap.as_ref()
                .and_then(|s| s.issues.iter().find(|i| i.number == issue))
                .and_then(|i| label_value(&i.labels, "node:"))
        })
        .unwrap_or_else(|| format!("unit-{issue}"));

    let token = match flag_value(args, "--token") {
        Some(t) => t.to_string(),
        None => match store.existing(repo, issue) {
            Ok(Some(c)) => c.token,
            Ok(None) => String::new(),
            Err(e) => return core_err(want_json, &e),
        },
    };

    let (record_written, claim_released) = if let Some(pr_num) = pr_opt {
        match land::resolve(
            repo, &node_id, issue, pr_num, &token, &store, &forge, &forge,
        ) {
            Ok(res) => (res.record_written, res.claim_released),
            Err(e) => return core_err(want_json, &e),
        }
    } else {
        let ans_path = answer_file.expect("checked Some");
        let raw = match fs::read_to_string(ans_path) {
            Ok(s) => s,
            Err(e) => return core_err(want_json, &CoreError::Io(format!("{ans_path}: {e}"))),
        };
        let parsed: Value = match serde_json::from_str(&raw) {
            Ok(v) => v,
            Err(e) => return core_err(want_json, &CoreError::Parse(format!("{ans_path}: {e}"))),
        };
        let Some(answer) = parsed
            .get("answer")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
        else {
            return core_err(
                want_json,
                &CoreError::Parse(format!("{ans_path}: missing non-empty `answer`")),
            );
        };
        let asset_ref = parsed.get("asset_ref").cloned().unwrap_or(Value::Null);
        let existing_comments = match forge.comments(repo, issue) {
            Ok(c) => c,
            Err(e) => return core_err(want_json, &e),
        };
        let already = existing_comments.iter().any(|b| b.starts_with(RECORD_MARK));
        if !already {
            let record = json!({
                "node_id": node_id,
                "answer": answer,
                "asset_ref": asset_ref,
            });
            let body = format!("{RECORD_MARK}\n```json\n{record}\n```");
            if let Err(e) = forge.comment(repo, issue, &body) {
                return core_err(want_json, &e);
            }
        }
        if let Err(e) = forge.close(repo, issue) {
            return core_err(want_json, &e);
        }
        let released = if token.is_empty() {
            false
        } else {
            match claim::release(&store, &forge, repo, issue, &token) {
                Ok(r) => r,
                Err(e) => return core_err(want_json, &e),
            }
        };
        (!already, released)
    };

    if want_json {
        print_json(&json!({
            "unit": format!("{repo}#{issue}"),
            "record_written": record_written,
            "claim_released": claim_released,
            "state": "closed",
        }));
    } else {
        println!(
            "{repo}#{issue}: closed (record_written={record_written}, claim_released={claim_released})"
        );
    }
    ExitCode::SUCCESS
}

fn print_json(value: &Value) {
    if let Ok(text) = serde_json::to_string_pretty(value) {
        println!("{text}");
    }
}

fn usage_err(want_json: bool, message: &str) -> ExitCode {
    code_err(want_json, ErrorCode::Usage, message, 2)
}

fn code_err(want_json: bool, code: ErrorCode, message: &str, exit: u8) -> ExitCode {
    if want_json {
        let body = ErrorBody::new(code, message);
        print_json(&json!({ "error": body }));
    }
    eprintln!("{message}");
    ExitCode::from(exit)
}

fn core_err(want_json: bool, err: &CoreError) -> ExitCode {
    let body = ErrorBody::from(err);
    if want_json {
        print_json(&json!({ "error": body }));
    }
    eprintln!("{}", body.message);
    ExitCode::from(1)
}
