What: AUTO-3. `review_brief` (crates/core/src/autopilot/passes.rs) tells the reviewer to end with `VERDICT: PASS <head sha>`, but `verdict_in` (crates/core/src/github/poll.rs) accepts only `VERDICT: PASS` or `VERDICT: FAIL`, so a reviewer who follows the brief is never read and nothing auto-merges. Fix only the parser: a verdict line may carry one extra trailing token, the head sha (7 to 40 hexadecimal characters), after PASS or FAIL. Split the line's last whitespace-separated token off after the `*`, `_` and backtick markup is removed, and only when it is such a sha; then apply today's rule to the rest. Do not change the brief or its locked test. Update the `docs/code-map.md` line of each source file you change (find it by file name; line numbers move) and keep the code map tests green.

Where (change only these):
- `crates/core/src/github/poll.rs`
- `crates/core/tests/gh_verdict_sha.rs`
- `docs/code-map.md`

Locked tests (must pass unedited):
- `crates/core/tests/gh_parse_repo.rs`
- `crates/core/tests/auto_after_poll_review.rs`

Size: Easy (Rust and, where a file under `app/` is listed, the face; any platform)

Done when:
1. `verdict_in("VERDICT: PASS 0123abc")` and `verdict_in("`VERDICT: FAIL aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa`")` give `Some("PASS")` and `Some("FAIL")`; `**VERDICT: PASS** 0123abc` gives `Some("PASS")`.
2. `VERDICT: PASS pending`, `VERDICT: PASS 0123abc extra`, `VERDICT: MAYBE 0123abc` and `The VERDICT: PASS 0123abc` give `None`.
3. `parse_repo` over a PR whose only comment ends `VERDICT: PASS <40-hex head sha>` records one PASS verdict on that PR.
4. `crates/core/tests/gh_parse_repo.rs` and `crates/core/tests/auto_after_poll_review.rs` pass unedited; `review_brief` is unchanged.
5. The doc comment of `verdict_in` states the new rule.
6. The PR body says that `merge_pr.py` (pipeline repo) applies its own verdict rule to the same comment and was not changed here.
7. Every `verify` command gives its expected result, and the `tools/ci.sh` part for what changed passes; the output is in the PR body.

Verify:
- `cargo test -p switchboard-core --test gh_verdict_sha` (fail-before)
- `tools/ci.sh rust` (pass)

Roadmap node: `roadmap/nodes/review-verdict-head.json` (wave 7 of `ROADMAP.md`, "Build waves"). Found by the 2026-12-23 Spec check: the Must's code is written and tested but no face calls it, or the two sides disagree.

## Qwen brief
Expectation: the "Done when" list above, item by item.
Code map snippet:
```
`crates/core/src/github/poll.rs` · present · GH-1, GH-2, GH-3: the 10-minute poll (`Poller::tick`), the Refresh button (`Poller::refresh_all`), the ETag skip (`unchanged`) and refresh-on-action (`Poller::after_write`).
```
