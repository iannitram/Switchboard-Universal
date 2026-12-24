What: AUTO-1: anything about to spend a pool asks `fleet budget allow` first and obeys it; FD-3: a braked pool is skipped. When a chat moves, `rewrite_summary` (crates/core/src/frontdoor/answer.rs) asks the outgoing model to rewrite the rolling summary with no budget check, and a chat moves most often because that very pool is braked. (1) answer.rs: `AnswerContext` gains the field `pub may_spend: &'a dyn Fn(&str) -> bool`, documented as AUTO-1's gate for a call this module makes on its own: true when the service's pool may spend now. At the top of `rewrite_summary`, before `adapter_for`: `if !(ctx.may_spend)(&from.service) { return Ok(None); }`. `None` is what the function already answers when the outgoing model cannot be reached, and `plan_move` then keeps the stored summary as it is (an empty one for a chat that has none); the packet still carries the last 6 turns and every link, and the move goes on. Nothing else asks this gate: the answering turn's own pool was checked by the router. (2) crates/core/src/frontdoor/ask.rs builds `AnswerContext` twice; give both `may_spend: &|service| crate::autopilot::may_spend(fleet, service).unwrap_or(false),` (a gate that fails is a no). (3) Five locked test files build `AnswerContext { .. }` once each and stop compiling: crates/core/tests/fd_answer.rs, fd_queued_ask.rs, fd_sticky_chat.rs, fd_work_tree.rs and waiting_handoffs.rs. In each add the one line `may_spend: &|_| true,` to that literal and change nothing else. Write the new test first in crates/core/tests/fd_summary_budget.rs, with the fake chat transport and the helpers of fd_sticky_chat.rs (`Chat`, `to`, `opened`). If a locked test of the CLI counts the fleet stub's calls and the one more `budget allow` of a move breaks it, do not edit it: say so in the pull request. Update the `docs/code-map.md` line of each source file you change (find it by file name; line numbers move; a line stays under 400 bytes) and keep the code map tests green.

Where (change only these):
- `crates/core/src/frontdoor/answer.rs`
- `crates/core/src/frontdoor/ask.rs`
- `crates/core/tests/fd_summary_budget.rs`
- `crates/core/tests/fd_answer.rs`
- `crates/core/tests/fd_queued_ask.rs`
- `crates/core/tests/fd_sticky_chat.rs`
- `crates/core/tests/fd_work_tree.rs`
- `crates/core/tests/waiting_handoffs.rs`
- `docs/code-map.md`

Locked tests (must pass unedited):
- `crates/core/tests/fd_summary_check.rs`
- `crates/cli/tests/frontdoor_cli.rs`

Size: Medium (Rust and, where a file under `app/` is listed, the face; any platform)

Done when:
1. A move off a service for which `may_spend` answers false makes no summary call: the fake transport saw only the incoming model's answer call, and the move row and the reply's `moved_from` are stored as on any move.
2. That move's summary row holds the summary stored before it (an empty text for a chat that had none) and the `covers_turns` it had.
3. With `may_spend` true for every service the calls are those `fd_sticky_chat.rs` expects: one summary ask, then the answer.
4. `may_spend` is asked with the outgoing service's id, once in a move, and not at all on a turn that does not move or when the cached summary is reused.
5. `fd_summary_check.rs`, `fd_headless.rs`, `fd_send_held_job.rs` and the CLI's `frontdoor_cli.rs` and `mcp_frontdoor.rs` pass unedited; the five files named in `what` pass with only the one line added.
6. Every `verify` command gives its expected result, and the `tools/ci.sh` part for what changed passes; the output is in the PR body.

Verify:
- `cargo test -p switchboard-core --test fd_summary_budget` (fail-before)
- `tools/ci.sh rust` (pass)

Roadmap node: `roadmap/nodes/summary-budget.json` (wave 10 of `ROADMAP.md`, "Build waves"). Made on 2026-12-24 from the `unspecified:` gap `summary-budget`, after reading the code: no ruling of the owner's is needed to build it.
