What: FD-2, FD-11. When the local labeller fails, `FallbackLabeller` asks a paid model for the request kind and the reply's tokens and cost are dropped. My ruling of 2026-12-25: its cost is recorded on the chat thread as its own row. (1) crates/core/src/frontdoor/labeller.rs: add `#[derive(Debug, Clone, PartialEq)] pub struct LabelSpent { pub service: String, pub model: String, pub tokens_in: Option<u64>, pub tokens_out: Option<u64>, pub cost_usd: Option<f64> }`. `SmallLabeller` gains the provided method `fn take_spent(&self) -> Option<LabelSpent> { None }` (doc: what the last paid call spent, given once). `PaidLabeller` keeps a `std::sync::Mutex<Option<LabelSpent>>`: `label` stores one from the adapter's `Answer` (`service`, `model`, `tokens_in`, `tokens_out`, `cost_usd`) after every call that got an answer, whether or not the answer names a known kind, and `take_spent` takes it out. `FallbackLabeller` keeps one too (made inside `new`, whose signature does not change): after the paid labeller's `label` it stores `paid.take_spent()`, and its own `take_spent` takes that out. No other labeller changes. (2) crates/core/src/frontdoor/answer.rs: `pub const LABELLER_ROLE: &str = "labeller";` beside `SUMMARY_ROLE`. (3) crates/core/src/frontdoor/ask.rs, `ask_on`, the real ask only (a dry run writes nothing): once the reply is made, `seams.small.and_then(|small| small.take_spent())`; when it is `Some` and the reply has a `handoff_id`, append to that thread with `ThreadStore::append` a `JobRow` with `role: Some(LABELLER_ROLE)`, `lane: Some(service)`, `model: Some(model)`, `tokens_in`, `tokens_out`, `tokens` (their sum when both are there), `cost_usd`, `handoff_id`, `source: RowSource::Chat`, and no `kind`, `text` or `outcome`; every other field is the default. A failed append is one stderr line `switchboard: the labeller's call was not logged: <error>` and the ask's reply is returned as it was. A reply with no thread writes no row here and opens no thread: by my ruling of 2026-12-25 (the third set) that call's cost goes in Switchboard's own file in its data folder, `labelling-costs.jsonl`, which the next node, `labeller-no-thread`, builds; nothing is written into the fleet's ledger. Keep the `LabelSpent` handling in one place so that node can add its row beside the thread's. The test of that ask checks the thread store alone (no thread was opened), not the whole data folder: the next node writes a file there. (4) crates/core/src/reports.rs, `from_thread`: the last row that decides the report's lane, model and outcome skips the labeller role as it skips the summary role (add `const LABELLER_ROLE: &str = "labeller";` beside the file's `SUMMARY_ROLE`); the row still counts in the cost. Write the tests first in the new file crates/core/tests/fd_labeller_tally.rs: a fake `ChatAdapter` for the paid labeller as crates/core/tests/fd_labeller_small.rs has one; for `ask_on`, a `SmallLabeller` of the test's own whose `take_spent` gives a fixed `LabelSpent` once (crates/core/tests/fd_headless.rs is the model for calling `ask_on`). Update the `docs/code-map.md` line of each source file you change (find it by file name; line numbers move; a line stays under 400 bytes) and keep the code map tests green.

Where (change only these):
- `crates/core/src/frontdoor/labeller.rs`
- `crates/core/src/frontdoor/answer.rs`
- `crates/core/src/frontdoor/ask.rs`
- `crates/core/src/reports.rs`
- `crates/core/tests/fd_labeller_tally.rs`
- `docs/code-map.md`

Locked tests (must pass unedited, except where "What" names an edit):
- `crates/core/tests/fd_labeller_small.rs`
- `crates/core/tests/fd_labeller_rules.rs`
- `crates/core/tests/fd_route.rs`
- `crates/core/tests/fd_qwen_fallback.rs`
- `crates/core/tests/fd_headless.rs`

Size: Medium (Rust and, where a file under `app/` is listed, the face; any platform)

Done when:
1. `PaidLabeller::label` over an adapter that answers with 12 tokens in, 3 out and a cost: `take_spent` gives those numbers with the adapter's service and model once, then `None`.
2. A `FallbackLabeller` whose local labeller fails gives the paid call's `LabelSpent`; one whose local labeller answers gives `None`.
3. A real ask whose labeller reports a spend and whose reply has a thread leaves one row with role `labeller` on that thread, with the lane, model, tokens and cost, and no kind.
4. A dry run and an ask whose reply has no thread write no such row.
5. `ThreadStore::turns` of that thread does not include the labeller row, and `router::learned_pick` over the thread's rows does not count it.
6. `reports::from_thread` over a thread whose last row is the labeller's names the lane and model of the turn before it, and its cost includes the labeller's.
7. `fd_labeller_small.rs`, `fd_labeller_rules.rs`, `fd_route.rs`, `fd_qwen_fallback.rs` and `fd_headless.rs` pass unedited.
8. Every `verify` command gives its expected result, and the `tools/ci.sh` part for what changed passes; the output is in the PR body.

Verify:
- `cargo test -p switchboard-core --test fd_labeller_tally` (fail-before)
- `tools/ci.sh rust` (pass)

Roadmap node: `roadmap/nodes/labeller-tally.json` (wave 14 of `ROADMAP.md`, "Build waves"). Made on 2026-12-25 from the owner's ruling of that day, number 9 (the paid labeller's cost is recorded on the chat thread as its own row), on the `unspecified:` gap `untallied-calls`. Changed on 2026-12-25 by the owner's second set of rulings that day, ruling 29: an ask with no thread gets no thread for the row. Changed again that day by the third set, ruling 33, which replaces ruling 29: that cost goes in Switchboard's own file, built by node `labeller-no-thread`, not in the fleet ledger.
