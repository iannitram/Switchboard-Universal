What: FD-11: each call logs service, model, tokens and cost. The call that rewrites the rolling summary at a move (`rewrite_summary`, crates/core/src/frontdoor/answer.rs; asked once more through `packet::checked_summary` when the first answer leaves something out) keeps only the answer's text, so a thread's totals in Reports (`reports::from_thread` sums `tokens` and `cost_usd` over the thread's rows) miss it. Tally it on the thread's one summary row, which `record_move` writes again at each move. (1) Add a private `#[derive(Debug, Clone, Copy, Default, PartialEq)] struct Spent { tokens_in: Option<u64>, tokens_out: Option<u64>, cost_usd: Option<f64> }` with `fn of(answer: &Answer) -> Spent` and `fn add(self, other: Spent) -> Spent` (each field: `None` when both are `None`, else the sum of the known ones). (2) `rewrite_summary` returns `Result<Option<(String, Spent)>, CoreError>`: the `Spent` of the first answer plus, when the second ask ran and its call succeeded, the second answer's (a `Cell<Spent>` the `again` closure adds to). (3) `Move` gains `spent: Spent`. `plan_move` sets it to what the stored summary row already holds in `tokens_in`, `tokens_out` and `cost_usd`, plus this move's calls (nothing when no model was asked), so the row carries the thread's running total and a reused summary keeps it. (4) `record_move` writes `tokens_in`, `tokens_out` and `cost_usd` on the summary row, and `tokens` as the sum of the two when both are known (as `adapters::log_row` does); the row's `lane` and `model` stay the outgoing model's. No new row and no new role: `is_turn`, `open_chat`, `moves` and the turn indexes are untouched. The paid labeller's call is not part of this node: it runs before the ask has a thread (`untallied-calls` in ROADMAP.md). Write the test first in the new file crates/core/tests/fd_summary_tally.rs, with the helpers of fd_sticky_chat.rs; the fake transport's replies must carry a usage block, as the reply in fd_answer.rs does (`"usage": {"prompt_tokens": 10, "completion_tokens": 4}`). Update the `docs/code-map.md` line of each source file you change (find it by file name; line numbers move; a line stays under 400 bytes) and keep the code map tests green.

Where (change only these):
- `crates/core/src/frontdoor/answer.rs`
- `crates/core/tests/fd_summary_tally.rs`
- `docs/code-map.md`

Locked tests (must pass unedited):
- `crates/core/tests/fd_sticky_chat.rs`
- `crates/core/tests/fd_summary_check.rs`
- `crates/core/tests/reports_moves.rs`

Size: Medium (Rust and, where a file under `app/` is listed, the face; any platform)

Done when:
1. After one move whose summary call reported 10 tokens in and 4 out, the thread's summary row has `tokens_in == Some(10)`, `tokens_out == Some(4)`, `tokens == Some(14)` and the cost the adapter gave that call.
2. A summary asked for twice (the first left out a link) tallies both calls: 20 in and 8 out.
3. A second move after a new turn adds its call to the row (20 in, 8 out after two single-call moves); a second move that reuses the cached summary leaves the numbers as they were.
4. A move whose outgoing model could not be reached, or was not asked (node `summary-budget`), keeps the stored numbers: `None` for a thread that had none.
5. `reports::from_thread` over the thread's rows counts the summary call's tokens in `cost.tokens`.
6. `fd_sticky_chat.rs`, `fd_summary_check.rs`, `fd_work_tree.rs`, `fd_answer.rs`, `fd_summary_budget.rs` and `reports_moves.rs` pass unedited.
7. Every `verify` command gives its expected result, and the `tools/ci.sh` part for what changed passes; the output is in the PR body.

Verify:
- `cargo test -p switchboard-core --test fd_summary_tally` (fail-before)
- `tools/ci.sh rust` (pass)

Roadmap node: `roadmap/nodes/summary-tally.json` (wave 10 of `ROADMAP.md`, "Build waves"). Made on 2026-12-24 from the `unspecified:` gap `untallied-calls`, after reading the code: no ruling of the owner's is needed to build it.
