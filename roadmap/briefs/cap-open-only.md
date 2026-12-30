What: GH-1. A repo with more than 1000 issues or 50 PRs in any state is partial on every read, so its cap warning stands in every view and no refresh clears it. My ruling of 2026-12-25: warn only when open issues or open PRs are cut. In crates/core/src/github/poll.rs: (1) `REPO_QUERY` asks for two counts at the repository level, on their own lines right after `isArchived`: `openIssueCount: issues(states: [OPEN]) { totalCount }` and `openPullCount: pullRequests(states: [OPEN]) { totalCount }`. Nothing else in the query changes (it still holds `pageInfo { hasNextPage }` three times). (2) `cut_short(answer)` (`answer` is the `repository` object, after `read_more_issues` has joined the pages): `labels` and `milestones` are as today. `issues` is listed only when its `hasNextPage` is true and, when `answer` holds a number at `/openIssueCount/totalCount`, fewer than that many of `/issues/nodes` have `state` equal to `OPEN`; `pulls` likewise with `/openPullCount/totalCount` and `/pullRequests/nodes`. An answer without the count is judged as today (the next-page flag alone), so recorded answers from before keep their meaning. The order of the list stays `issues`, `labels`, `milestones`, `pulls`. (3) `RepoSnapshot::partial`'s doc comment in crates/core/src/github/snapshot.rs says the same: for issues and PRs, only when an open one was left out. The warning texts in crates/core/src/read/mod.rs do not change. (4) SPEC.md, the GH-1 row only: replace `a read cut short at one of these marks the snapshot partial, and each view names the repo and the cap.` with `a read that left out an open issue or an open PR, or stopped at the label or milestone cap, marks the snapshot partial, and each view names the repo and the cap; closed issues and PRs left out raise no warning.` Write no issue number; the cell stays at most 800 characters. Write the tests first in the new file crates/core/tests/gh_partial_open.rs, through `parse_repo` over hand-built answers (crates/core/tests/gh_partial.rs is the model and is locked). Update the `docs/code-map.md` line of each source file you change (find it by file name; line numbers move; a line stays under 400 bytes) and keep the code map tests green.

Where (change only these):
- `crates/core/src/github/poll.rs`
- `crates/core/src/github/snapshot.rs`
- `crates/core/tests/gh_partial_open.rs`
- `SPEC.md`
- `docs/code-map.md`

Locked tests (must pass unedited, except where "What" names an edit):
- `crates/core/tests/gh_partial.rs`
- `crates/core/tests/gh_parse_repo.rs`
- `crates/core/tests/gh_poll_paging.rs`

Size: Medium (Rust and, where a file under `app/` is listed, the face; any platform)

Done when:
1. An answer whose issues say there is a next page, with `openIssueCount.totalCount` 2 and two `OPEN` issues among its nodes, parses to a snapshot whose `partial` is empty; with the count at 3 it is `["issues"]`.
2. The same for PRs with `openPullCount`: every open PR read gives no `pulls` in `partial`; one open PR left out gives `["pulls"]`.
3. An answer with a next page and no count key is partial as before.
4. Labels and milestones with a next page are partial whatever the counts say.
5. `REPO_QUERY` contains `openIssueCount: issues(states: [OPEN]) { totalCount }` and `openPullCount: pullRequests(states: [OPEN]) { totalCount }`, and `pageInfo { hasNextPage }` still three times.
6. SPEC.md's GH-1 row reads as `what` gives it; no other row changed.
7. `gh_partial.rs`, `gh_parse_repo.rs`, `gh_poll_paging.rs`, `gh_poll_tick.rs` and `auto_merge_pass.rs` pass unedited.
8. Every `verify` command gives its expected result, and the `tools/ci.sh` part for what changed passes; the output is in the PR body.

Verify:
- `cargo test -p switchboard-core --test gh_partial_open` (fail-before)
- `tools/ci.sh rust` (pass)
- `tools/ci.sh lint` (pass)

Roadmap node: `roadmap/nodes/cap-open-only.json` (wave 15 of `ROADMAP.md`, "Build waves"). Made on 2026-12-25 from the owner's ruling of that day, number 4 (warn only when open issues or open PRs are cut), on the `unspecified:` gap `cap-warning-standing`.

## Qwen brief
- Target tier: medium (`Gemini Helium (High)` / local `Qwen4-35B-A3B`).
- Expectation: the "Done when" list above, item by item (see `ROADMAP.md` "Surgical Wave & Unit Specifications" for full contracts and guardrails).
- Code map snippet:
```
`crates/core/src/github/poll.rs` · present · GH-1 to GH-3: the 10-minute poll (`Poller::tick`, `SnapshotStore::change`), Refresh (`refresh_all`), ETag skip, `after_write`, paged issues, open-only issue/PR caps in `partial`, PR verdicts (`verdict_in`).
`crates/core/src/github/snapshot.rs` · present · GH-1: `RepoSnapshot` and `SnapshotStore`, one locked JSON file per repo (`save`, `change`), `age_minutes`, `data_dir`, and `partial` (issues/PRs only when an open one was left out).
```
