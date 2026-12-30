//! GH-1, GH-2, GH-3: the 10-minute GraphQL poll, the ETag skip and refresh-on-action.

use super::snapshot::{Issue, Milestone, PullRequest, RepoSnapshot, ReviewVerdict, SnapshotStore};
use super::transport::GitHubTransport;
use crate::clock::{Clock, UnixSeconds};
use crate::CoreError;
use serde_json::{json, Value};

/// GH-1: ten minutes between reads.
pub const POLL_SECONDS: i64 = 600;

/// The fields read of each issue, the same on every page.
macro_rules! issue_fields {
    () => {
        r#"
      nodes {
        number title state body
        labels(first: 20) { nodes { name } }
        milestone { title }
        timelineItems(itemTypes: [CLOSED_EVENT], last: 1) {
          nodes { ... on ClosedEvent { closer { __typename ... on PullRequest { number } } } }
        }
      }
"#
    };
}

/// GH-1: the GraphQL query for one repo: issues (labels, milestone, body, closing PR), labels,
/// milestones, PRs (head, labels, closing refs, review verdict comments, check state),
/// ROADMAP.md and docs/code-map.md.
pub const REPO_QUERY: &str = concat!(
    r#"query($owner: String!, $name: String!) {
  repository(owner: $owner, name: $name) {
    isArchived
    openIssueCount: issues(states: [OPEN]) { totalCount }
    openPullCount: pullRequests(states: [OPEN]) { totalCount }
    labels(first: 100) { pageInfo { hasNextPage } nodes { name } }
    milestones(first: 50, states: [OPEN, CLOSED]) {
      pageInfo { hasNextPage }
      nodes { title openIssues: issues(states: [OPEN]) { totalCount } closedIssues: issues(states: [CLOSED]) { totalCount } }
    }
    issues(first: 100, orderBy: {field: UPDATED_AT, direction: DESC}) {
      pageInfo { hasNextPage endCursor }"#,
    issue_fields!(),
    r#"    }
    pullRequests(first: 50, orderBy: {field: UPDATED_AT, direction: DESC}) {
      pageInfo { hasNextPage }
      nodes {
        number title state isDraft headRefName headRefOid
        labels(first: 20) { nodes { name } }
        closingIssuesReferences(first: 10) { nodes { number } }
        comments(last: 100) { nodes { body createdAt } }
        commits(last: 100) { nodes { commit { oid committedDate statusCheckRollup { state } } } }
      }
    }
    roadmap: object(expression: "HEAD:ROADMAP.md") { ... on Blob { text } }
    codeMap: object(expression: "HEAD:docs/code-map.md") { ... on Blob { text } }
  }
}"#
);

/// GH-1: the issues after the cursor `$after`, in `REPO_QUERY`'s order and with its fields.
pub const ISSUES_PAGE_QUERY: &str = concat!(
    r#"query($owner: String!, $name: String!, $after: String!) {
  repository(owner: $owner, name: $name) {
    issues(first: 100, after: $after, orderBy: {field: UPDATED_AT, direction: DESC}) {
      pageInfo { hasNextPage endCursor }"#,
    issue_fields!(),
    r#"    }
  }
}"#
);

/// GH-1: the most issue pages one read asks for, the first included: at most 1000 issues are
/// stored, the newest updates first, and older ones are left out.
pub const MAX_ISSUE_PAGES: usize = 10;

/// GH-1: the most issues, labels, milestones and PRs one read holds.
pub const ISSUES_CAP: usize = MAX_ISSUE_PAGES * 100;
pub const LABELS_CAP: usize = 100;
pub const MILESTONES_CAP: usize = 50;
pub const PULLS_CAP: usize = 50;

/// The cap of the list `RepoSnapshot::partial` names, `None` for any other word.
pub fn cap_of(list: &str) -> Option<usize> {
    match list {
        "issues" => Some(ISSUES_CAP),
        "labels" => Some(LABELS_CAP),
        "milestones" => Some(MILESTONES_CAP),
        "pulls" => Some(PULLS_CAP),
        _ => None,
    }
}

/// GH-1: turn the GraphQL `data` for one repo into a snapshot.
pub fn parse_repo(
    repo: &str,
    data: &Value,
    read_at: UnixSeconds,
) -> Result<RepoSnapshot, CoreError> {
    let Some(answer) = data.get("repository") else {
        return Err(CoreError::Parse(format!(
            "{repo}: no repository in the answer"
        )));
    };
    if answer.is_null() {
        return Err(CoreError::GitHub(format!("{repo}: repository not found")));
    }

    let labels: Vec<String> = nodes(answer, "labels")
        .iter()
        .map(|n| str_at(n, "name"))
        .collect();
    let milestones: Vec<Milestone> = nodes(answer, "milestones")
        .iter()
        .map(|n| Milestone {
            title: str_at(n, "title"),
            open_issues: count_at(n, "openIssues"),
            closed_issues: count_at(n, "closedIssues"),
        })
        .collect();

    let mut issues: Vec<Issue> = nodes(answer, "issues")
        .iter()
        .map(|n| {
            let state = str_at(n, "state").to_lowercase();
            let closed_by_pr = if state == "closed" {
                nodes(n, "timelineItems")
                    .last()
                    .and_then(|t| t.get("closer"))
                    .filter(|c| c.get("__typename").and_then(Value::as_str) == Some("PullRequest"))
                    .and_then(|c| c.get("number").and_then(Value::as_u64))
            } else {
                None
            };
            Issue {
                number: num_at(n, "number"),
                title: str_at(n, "title"),
                state,
                labels: nodes(n, "labels")
                    .iter()
                    .map(|l| str_at(l, "name"))
                    .collect(),
                milestone: n
                    .get("milestone")
                    .and_then(|m| m.get("title"))
                    .and_then(Value::as_str)
                    .map(str::to_string),
                body: str_at(n, "body"),
                closed_by_pr,
            }
        })
        .collect();
    issues.sort_by_key(|i| i.number);

    let mut pulls: Vec<PullRequest> = nodes(answer, "pullRequests")
        .iter()
        .map(|n| {
            let labels: Vec<String> = nodes(n, "labels")
                .iter()
                .map(|l| str_at(l, "name"))
                .collect();
            let commits = nodes(n, "commits");
            let comments = nodes(n, "comments");
            let verdicts: Vec<ReviewVerdict> = comments
                .iter()
                .filter_map(|c| {
                    let (verdict, named) = verdict_line(&str_at(c, "body"))?;
                    Some(ReviewVerdict {
                        verdict: verdict.to_string(),
                        sha: match named {
                            Some(named) => named_sha(&commits, &named),
                            None => sha_at_or_before(&commits, &str_at(c, "createdAt")),
                        },
                        needs_me: verdict == "FAIL"
                            && !labels.iter().any(|l| l == "fixed-in-review"),
                    })
                })
                .collect();
            PullRequest {
                number: num_at(n, "number"),
                title: str_at(n, "title"),
                state: str_at(n, "state").to_lowercase(),
                head_sha: str_at(n, "headRefOid"),
                head_ref: str_at(n, "headRefName"),
                labels,
                closes: nodes(n, "closingIssuesReferences")
                    .iter()
                    .map(|c| num_at(c, "number"))
                    .collect(),
                verdicts,
                ci_on_head: ci_word(
                    commits
                        .last()
                        .and_then(|c| c.get("commit"))
                        .and_then(|c| c.get("statusCheckRollup"))
                        .and_then(|r| r.get("state"))
                        .and_then(Value::as_str),
                )
                .to_string(),
                draft: n.get("isDraft").and_then(Value::as_bool).unwrap_or(false),
            }
        })
        .collect();
    pulls.sort_by_key(|p| p.number);

    Ok(RepoSnapshot {
        repo: repo.to_string(),
        read_at,
        etag: None,
        archived: answer
            .get("isArchived")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        issues,
        pulls,
        milestones,
        labels,
        roadmap_md: text_of(answer, "roadmap"),
        code_map_md: text_of(answer, "codeMap"),
        partial: cut_short(answer),
    })
}

/// The lists of the answer that left items out at their cap, in `RepoSnapshot::partial`'s words:
/// for issues and PRs, only when an open one was left out (or no open count was returned).
fn cut_short(answer: &Value) -> Vec<String> {
    let has_next = |list: &str| {
        answer
            .get(list)
            .and_then(|l| l.pointer("/pageInfo/hasNextPage"))
            .and_then(Value::as_bool)
            == Some(true)
    };
    let open_cut = |list: &str, count_ptr: &str| {
        has_next(list)
            && match answer.pointer(count_ptr).and_then(Value::as_u64) {
                Some(open_total) => {
                    let open_read = nodes(answer, list)
                        .iter()
                        .filter(|n| str_at(n, "state") == "OPEN")
                        .count() as u64;
                    open_read < open_total
                }
                None => true,
            }
    };
    let mut out = Vec::new();
    if open_cut("issues", "/openIssueCount/totalCount") {
        out.push("issues".to_string());
    }
    if has_next("labels") {
        out.push("labels".to_string());
    }
    if has_next("milestones") {
        out.push("milestones".to_string());
    }
    if open_cut("pullRequests", "/openPullCount/totalCount") {
        out.push("pulls".to_string());
    }
    out
}

/// The R25 verdict in a PR comment body, the same rule as `merge_pr.py`: the last line that,
/// without whitespace and the `*`, `_`, backtick markup and in any case, is exactly
/// `VERDICT: PASS` or `VERDICT: FAIL`; `None` when there is none.
/// A line may also end with one extra word after the verdict, the head sha the review was of
/// (7 to 40 hexadecimal characters): that word is dropped before the rule is applied, so
/// `VERDICT: PASS 0123abc` is a PASS. Any other extra word makes the line no verdict.
pub fn verdict_in(body: &str) -> Option<&'static str> {
    verdict_line(body).map(|(verdict, _)| verdict)
}

/// `verdict_in`'s verdict with the head sha its line names, in lower case, if it names one.
fn verdict_line(body: &str) -> Option<(&'static str, Option<String>)> {
    let mut found = None;
    for line in body.lines() {
        let marked: String = line
            .chars()
            .filter(|c| *c != '*' && *c != '_' && *c != '`')
            .collect();
        let mut words: Vec<&str> = marked.split_whitespace().collect();
        let named = words
            .last()
            .filter(|last| is_head_sha(last))
            .map(|last| last.to_lowercase());
        if named.is_some() {
            words.pop();
        }
        let cleaned: String = words.concat().to_uppercase();
        if let Some(v) = match cleaned.as_str() {
            "VERDICT:PASS" => Some("PASS"),
            "VERDICT:FAIL" => Some("FAIL"),
            _ => None,
        } {
            found = Some((v, named));
        }
    }
    found
}

/// A word that is a head sha: 7 to 40 hexadecimal characters.
fn is_head_sha(word: &str) -> bool {
    (7..=40).contains(&word.len()) && word.chars().all(|c| c.is_ascii_hexdigit())
}

/// The cursor to read the next page of issues after, `None` when the answer names no next page.
fn next_cursor(data: &Value) -> Option<String> {
    let info = data.pointer("/repository/issues/pageInfo")?;
    if info.get("hasNextPage")?.as_bool()? {
        info.get("endCursor")?.as_str().map(str::to_string)
    } else {
        None
    }
}

/// Drop every issue node whose number comes again later in the list, keeping the order of the
/// rest. A node without a number is kept.
fn keep_last_of_each_number(issues: &mut Vec<Value>) {
    let mut seen = std::collections::HashSet::new();
    let mut kept: Vec<Value> = Vec::with_capacity(issues.len());
    for node in issues.drain(..).rev() {
        match node.get("number").and_then(Value::as_u64) {
            Some(number) if !seen.insert(number) => {}
            _ => kept.push(node),
        }
    }
    kept.reverse();
    *issues = kept;
}

/// `obj[key].totalCount`, 0 when missing.
fn count_at(obj: &Value, key: &str) -> u64 {
    obj.get(key)
        .and_then(|v| v.get("totalCount"))
        .and_then(Value::as_u64)
        .unwrap_or(0)
}

/// `obj[key]` as a u64, 0 when missing.
fn num_at(obj: &Value, key: &str) -> u64 {
    obj.get(key).and_then(Value::as_u64).unwrap_or(0)
}

/// `obj[key]` as a string, `""` when missing.
fn str_at(obj: &Value, key: &str) -> String {
    obj.get(key)
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}

/// `obj[key].nodes`, `[]` when the list (or its `nodes`) is missing.
fn nodes<'a>(obj: &'a Value, key: &str) -> Vec<&'a Value> {
    obj.get(key)
        .and_then(|v| v.get("nodes"))
        .and_then(Value::as_array)
        .map(|a| a.iter().collect())
        .unwrap_or_default()
}

/// `obj[key].text`, `None` when the object is null or has no `text`.
fn text_of(obj: &Value, key: &str) -> Option<String> {
    obj.get(key)
        .and_then(|o| o.get("text"))
        .and_then(Value::as_str)
        .map(str::to_string)
}

/// The head sha a verdict was posted after: the last commit committed at or before `at`
/// (ISO strings compared as strings), `""` when none is.
fn sha_at_or_before(commits: &[&Value], at: &str) -> String {
    commits
        .iter()
        .rev()
        .find(|c| {
            c.get("commit")
                .and_then(|c| c.get("committedDate"))
                .and_then(Value::as_str)
                .is_some_and(|d| d <= at)
        })
        .and_then(|c| c.get("commit"))
        .and_then(|c| c.get("oid"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}

/// GH-5: the sha of a verdict that names one: the PR commit it is (or abbreviates), newest
/// first, else the name as written, which is no head. A PASS that names an older commit is so
/// never taken for the head's, even when the head was pushed before the comment was posted.
fn named_sha(commits: &[&Value], named: &str) -> String {
    commits
        .iter()
        .rev()
        .filter_map(|c| c.get("commit")?.get("oid")?.as_str())
        .find(|oid| oid.starts_with(named))
        .unwrap_or(named)
        .to_string()
}

/// The check rollup state on the head, in the four words the views use.
fn ci_word(state: Option<&str>) -> &'static str {
    match state {
        Some("SUCCESS") => "success",
        Some("FAILURE") | Some("ERROR") => "failure",
        Some("PENDING") | Some("EXPECTED") => "pending",
        _ => "none",
    }
}

/// GH-2: true when the REST conditional request answered 304 (unchanged), so no GraphQL read.
pub fn unchanged(
    transport: &dyn GitHubTransport,
    repo: &str,
    etag: Option<&str>,
) -> Result<(bool, Option<String>), CoreError> {
    let path = format!("/repos/{repo}/events");
    let a = transport.rest_get(&path, etag)?;
    match a.status {
        304 => Ok((true, a.etag.or_else(|| etag.map(String::from)))),
        200 => Ok((false, a.etag)),
        n => Err(CoreError::GitHub(format!("GET {path} answered {n}"))),
    }
}

/// The poller: which repos are due, read them, store them.
pub struct Poller<'a> {
    pub transport: &'a dyn GitHubTransport,
    pub store: &'a SnapshotStore,
    pub clock: &'a dyn Clock,
    /// The constellations' repos, `owner/name`.
    pub repos: Vec<String>,
}

impl Poller<'_> {
    /// GH-1: read every repo whose snapshot is `POLL_SECONDS` old or more (or missing). Returns
    /// the repos read; the first error met is returned at the end, the other repos are still read.
    pub fn tick(&self) -> Result<Vec<String>, CoreError> {
        let now = self.clock.now();
        let mut read = Vec::new();
        let mut first_error = None;
        for repo in &self.repos {
            // A stored snapshot that does not read is read again as if it were missing, so the
            // new read replaces it (#350).
            let stored = self.store.load(repo).ok().flatten();
            let due = match &stored {
                None => true,
                Some(snap) => now - snap.read_at >= POLL_SECONDS,
            };
            if !due {
                continue;
            }
            match &stored {
                Some(old) => match unchanged(self.transport, repo, old.etag.as_deref()) {
                    // Set on the snapshot in the file now: another writer may have saved
                    // one since `old` was read.
                    Ok((true, etag)) => match self.store.change(repo, |snap| {
                        snap.read_at = now;
                        snap.etag = etag.clone();
                        true
                    }) {
                        Ok(_) => read.push(repo.clone()),
                        Err(e) => {
                            first_error.get_or_insert(e);
                        }
                    },
                    Ok((false, etag)) => match self.read_one(repo, etag) {
                        Ok(()) => read.push(repo.clone()),
                        Err(e) => {
                            first_error.get_or_insert(e);
                        }
                    },
                    Err(e) => {
                        first_error.get_or_insert(e);
                    }
                },
                None => match self.read_one(repo, None) {
                    Ok(()) => read.push(repo.clone()),
                    Err(e) => {
                        first_error.get_or_insert(e);
                    }
                },
            }
        }
        match first_error {
            Some(e) => Err(e),
            None => Ok(read),
        }
    }

    /// The Refresh button: read every repo now, whatever its age, keeping the stored ETag.
    pub fn refresh_all(&self) -> Result<Vec<String>, CoreError> {
        let mut read = Vec::new();
        let mut first_error = None;
        for repo in &self.repos {
            let etag = self.store.load(repo).ok().flatten().and_then(|s| s.etag);
            match self.read_one(repo, etag) {
                Ok(()) => read.push(repo.clone()),
                Err(e) => {
                    first_error.get_or_insert(e);
                }
            }
        }
        match first_error {
            Some(e) => Err(e),
            None => Ok(read),
        }
    }

    /// GH-1: one repo: split it, the GraphQL read, the snapshot, stored with its ETag. Nothing
    /// is stored when any step fails, so the old snapshot stays.
    fn read_one(&self, repo: &str, etag: Option<String>) -> Result<(), CoreError> {
        let Some((owner, name)) = repo.split_once('/') else {
            return Err(CoreError::GitHub(format!("not owner/name: {repo}")));
        };
        let mut data = self
            .transport
            .graphql(REPO_QUERY, &json!({"owner": owner, "name": name}))?;
        self.read_more_issues(repo, owner, name, &mut data)?;
        let mut snap = parse_repo(repo, &data, self.clock.now())?;
        snap.etag = etag;
        self.store.save(&snap)
    }

    /// GH-1: while the answer says there are more issues, read the next page and append its
    /// issues to the first answer's, up to `MAX_ISSUE_PAGES` pages in all. A page without an
    /// issue list is an error. An issue met on two pages (the list moves when an issue is
    /// updated between two reads) is kept once, as last read, so no view counts it twice.
    fn read_more_issues(
        &self,
        repo: &str,
        owner: &str,
        name: &str,
        data: &mut Value,
    ) -> Result<(), CoreError> {
        let mut after = next_cursor(data);
        // The `pageInfo` of the last page read after the first.
        let mut last_info = None;
        for _ in 1..MAX_ISSUE_PAGES {
            let Some(cursor) = after else {
                break;
            };
            let variables = json!({"owner": owner, "name": name, "after": cursor});
            let mut page = self.transport.graphql(ISSUES_PAGE_QUERY, &variables)?;
            after = next_cursor(&page);
            let (Some(Value::Array(all)), Some(Value::Array(more))) = (
                data.pointer_mut("/repository/issues/nodes"),
                page.pointer_mut("/repository/issues/nodes"),
            ) else {
                return Err(CoreError::GitHub(format!(
                    "{repo}: no issues in the next page"
                )));
            };
            all.append(more);
            last_info = Some(page.pointer("/repository/issues/pageInfo").cloned());
        }
        if let Some(info) = last_info {
            // The last page says whether the read stopped with more to come.
            if let Some(first) = data.pointer_mut("/repository/issues/pageInfo") {
                *first = info.unwrap_or(Value::Null);
            }
            if let Some(Value::Array(all)) = data.pointer_mut("/repository/issues/nodes") {
                keep_last_of_each_number(all);
            }
        }
        Ok(())
    }

    /// GH-3: re-read one repo right after a write to it.
    pub fn after_write(&self, repo: &str) -> Result<(), CoreError> {
        let etag = self.store.load(repo).ok().flatten().and_then(|s| s.etag);
        self.read_one(repo, etag)
    }
}
