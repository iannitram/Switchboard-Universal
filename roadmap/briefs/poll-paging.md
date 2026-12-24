What: GH-1, SKY-2, SKY-5. `REPO_QUERY` (crates/core/src/github/poll.rs) reads only the 100 most recently updated issues, so a bigger repo shows wrong progress and false dark stars. Add `pageInfo { hasNextPage endCursor }` inside `issues(...)` of `REPO_QUERY` (its variables stay `$owner`, `$name`), and add a second query `ISSUES_PAGE_QUERY` with `$owner`, `$name`, `$after` that asks `issues(first: 100, after: $after, ...)` for the same node fields. In `Poller::read_one`, while `hasNextPage` is true, read the next page and append its nodes to the first answer's `repository.issues.nodes` before `parse_repo`, up to `MAX_ISSUE_PAGES = 10` pages in all (1000 issues, newest updates first; write that bound in the constant's doc comment). Pull requests stay at 50. A page that fails stores nothing, so the old snapshot stays. Update the `docs/code-map.md` line of each source file you change (find it by file name; line numbers move) and keep the code map tests green.

Where (change only these):
- `crates/core/src/github/poll.rs`
- `crates/core/tests/gh_poll_paging.rs`
- `docs/code-map.md`

Locked tests (must pass unedited):
- `crates/core/tests/gh_parse_repo.rs`
- `crates/core/tests/gh_poll_tick.rs`

Size: Medium (Rust and, where a file under `app/` is listed, the face; any platform)

Done when:
1. With a fake transport answering 100 issues with `hasNextPage: true` and then 50 more, the stored snapshot holds all 150, sorted by number, and the second request carries `after` = the first `endCursor`.
2. With `hasNextPage` false or `pageInfo` missing there is exactly one GraphQL request.
3. A transport that always says `hasNextPage: true` is asked exactly `MAX_ISSUE_PAGES` times and the issues read are stored.
4. A failing second page returns the error and leaves the stored snapshot unchanged.
5. `gh_parse_repo.rs`, `gh_poll_tick.rs`, `gh_etag_skip.rs` and `gh_after_write.rs` pass unedited.
6. Every `verify` command gives its expected result, and the `tools/ci.sh` part for what changed passes; the output is in the PR body.

Verify:
- `cargo test -p switchboard-core --test gh_poll_paging` (fail-before)
- `tools/ci.sh rust` (pass)

Roadmap node: `roadmap/nodes/poll-paging.json` (wave 7 of `ROADMAP.md`, "Build waves"). Found by the 2026-12-23 Spec check: the Must's code is written and tested but no face calls it, or the two sides disagree.
