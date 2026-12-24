What: GH-1. One read holds at most 1000 issues (`MAX_ISSUE_PAGES` pages of 100), 100 labels, 50 milestones and 50 pull requests (`REPO_QUERY`, crates/core/src/github/poll.rs); a bigger repo is stored cut short and nothing says so. (1) crates/core/src/github/snapshot.rs: add to `RepoSnapshot` the field `#[serde(default)] pub partial: Vec<String>`, documented as the lists this read cut short at its cap, out of `issues`, `labels`, `milestones` and `pulls`, in that order; empty for a whole read and for a snapshot stored before the field. Every `RepoSnapshot { .. }` in the tests ends in `..Default::default()`; only `parse_repo` builds one in full. (2) poll.rs: add `pageInfo { hasNextPage }` inside `labels(first: 100)`, `milestones(first: 50, ...)` and `pullRequests(first: 50, ...)` of `REPO_QUERY` (the issues list has its own); add `pub const ISSUES_CAP: usize = MAX_ISSUE_PAGES * 100;`, `pub const LABELS_CAP: usize = 100;`, `pub const MILESTONES_CAP: usize = 50;`, `pub const PULLS_CAP: usize = 50;` and `pub fn cap_of(list: &str) -> Option<usize>` (`issues`, `labels`, `milestones`, `pulls` give their cap, anything else `None`). (3) `parse_repo` fills `partial`: a list is cut short when `data` holds `true` at `/repository/<list>/pageInfo/hasNextPage`, for `issues`, `labels`, `milestones` and `pullRequests` (stored as `pulls`); a missing `pageInfo` is a whole read. (4) `Poller::read_more_issues`: when it read at least one more page, write the last page's `pageInfo` over the first answer's `/repository/issues/pageInfo`, so that after the loop `hasNextPage` is true only when the read stopped with more to come (the page bound was reached, or a next page was named without a cursor). The 304 path of `tick` clones the old snapshot and so keeps its `partial`. (5) SPEC.md, the GH-1 row only: after `keep it as the snapshot.` add the sentence `One read holds at most the 1000 most recently updated issues, 100 labels, 50 milestones and the 50 most recently updated PRs; a read cut short at one of these marks the snapshot partial, and each view names the repo and the cap.` Write no issue number in SPEC.md. Write the tests first in the new file crates/core/tests/gh_partial.rs; the fake transport and the `page` helper of crates/core/tests/gh_poll_paging.rs are the model. The warning the views show is the next node, `partial-warnings`. This node comes after `seen-after-merge` only because both change snapshot.rs. Update the `docs/code-map.md` line of each source file you change (find it by file name; line numbers move; a line stays under 400 bytes) and keep the code map tests green.

Where (change only these):
- `crates/core/src/github/snapshot.rs`
- `crates/core/src/github/poll.rs`
- `crates/core/tests/gh_partial.rs`
- `SPEC.md`
- `docs/code-map.md`

Locked tests (must pass unedited):
- `crates/core/tests/gh_parse_repo.rs`
- `crates/core/tests/gh_poll_paging.rs`
- `crates/core/tests/gh_poll_tick.rs`

Size: Medium (Rust and, where a file under `app/` is listed, the face; any platform)

Done when:
1. `parse_repo` over an answer with `labels.pageInfo.hasNextPage: true` and nothing else gives `partial == ["labels"]`; with all four true it gives `["issues", "labels", "milestones", "pulls"]`; with no `pageInfo` anywhere it gives an empty list.
2. A read over a transport that always says there are more issues stores a snapshot with `partial == ["issues"]`; a read of two pages whose second says `hasNextPage: false` stores an empty `partial`.
3. A first page that names more issues without a cursor stores `partial == ["issues"]`.
4. A snapshot file with no `partial` key loads with an empty `partial`; after a 304 answer the stored snapshot still has the `partial` it had.
5. `cap_of("issues")` is `Some(1000)`, `cap_of("labels")` is `Some(100)`, `cap_of("milestones")` and `cap_of("pulls")` are `Some(50)`, `cap_of("x")` is `None`; `REPO_QUERY.matches("pageInfo { hasNextPage }").count()` is 3.
6. SPEC.md's GH-1 row states the four caps and no other row changed.
7. `gh_parse_repo.rs`, `gh_poll_paging.rs`, `gh_poll_tick.rs`, `gh_etag_skip.rs`, `gh_snapshot_store.rs` and `auto_merge_pass.rs` pass unedited.
8. Every `verify` command gives its expected result, and the `tools/ci.sh` part for what changed passes; the output is in the PR body.

Verify:
- `cargo test -p switchboard-core --test gh_partial` (fail-before)
- `tools/ci.sh rust` (pass)

Roadmap node: `roadmap/nodes/snapshot-partial.json` (wave 9 of `ROADMAP.md`, "Build waves"). Made on 2026-12-24 from the `unspecified:` gap `partial-snapshot`, after reading the code: no ruling of the owner's is needed to build it.
