What: FD-6. A move off a pool that may not spend carries the stored (or an empty) summary: `rewrite_summary` in crates/core/src/frontdoor/answer.rs returns `None` when `(ctx.may_spend)(&from.service)` is false. My ruling of 2026-12-25: free local Qwen writes it then. (1) `AnswerContext` gains the field `pub qwen_model: Option<&'a str>` right after `qwen_base_url` (doc: the local Qwen model's name, `None` when the fleet config names none). Add `pub fn qwen_model(fleet: &FleetBridge, machine: Option<&str>) -> Option<String>` beside `qwen_base_url`: `FleetModels::read_qwen_endpoint(fleet, machine).map(|(model, _)| model)`. (2) crates/core/src/frontdoor/ask.rs builds `AnswerContext` in two places; each fills `qwen_model` from `answer::qwen_model(..)` with the same machine argument its `qwen_base_url` line uses. (3) Seven test files build `AnswerContext` field by field and each gets exactly one new line, `qwen_model: None,`, after its `qwen_base_url` line and nothing else: crates/core/tests/fd_queued_ask.rs, fd_summary_tally.rs, fd_sticky_chat.rs, waiting_handoffs.rs, fd_answer.rs, fd_summary_budget.rs and fd_work_tree.rs. With `None` they behave as before. (4) In `rewrite_summary`: when the outgoing pool may spend, nothing changes. When it may not: if `from.service` is not `qwen`, `ctx.qwen_base_url` and `ctx.qwen_model` are both `Some`, and `(ctx.may_spend)("qwen")` is true, the same request is sent through `adapter_for("qwen", ctx)` with the Qwen model's name in place of `from.model`; in every other case it returns `Ok(None)` as today, and the gate is not asked about `qwen` unless both Qwen fields are set. A Qwen that cannot be reached is the existing `cannot be reached` path (`None`). What the call spent is tallied as a summary call is today. (5) SPEC.md, the FD-6 row only: replace `the rolling summary (rewritten by the outgoing model at each handoff, never stacked)` with `the rolling summary (rewritten at each handoff, never stacked: by the outgoing model, or by local Qwen when that model's pool may not spend; if neither can, the earlier one is carried and the chat says so)`. The cell stays at most 800 characters; write no issue number. Write the tests first in the new file crates/core/tests/fd_summary_qwen.rs; the harness of crates/core/tests/fd_summary_budget.rs (its `Chat` helper with `braked`, `gated` and the fake transport) is the model, copied, with `qwen_model: Some("qwen-test")`. The line the chat shows when no summary could be written is the next node, `summary-note`. Update the `docs/code-map.md` line of each source file you change (find it by file name; line numbers move; a line stays under 400 bytes) and keep the code map tests green.

Where (change only these):
- `crates/core/src/frontdoor/answer.rs`
- `crates/core/src/frontdoor/ask.rs`
- `crates/core/tests/fd_summary_qwen.rs`
- `crates/core/tests/fd_queued_ask.rs`
- `crates/core/tests/fd_summary_tally.rs`
- `crates/core/tests/fd_sticky_chat.rs`
- `crates/core/tests/waiting_handoffs.rs`
- `crates/core/tests/fd_answer.rs`
- `crates/core/tests/fd_summary_budget.rs`
- `crates/core/tests/fd_work_tree.rs`
- `SPEC.md`
- `docs/code-map.md`

Locked tests (must pass unedited, except where "What" names an edit):
- `crates/core/tests/fd_summary_budget.rs`
- `crates/core/tests/fd_summary_tally.rs`
- `crates/core/tests/fd_answer.rs`
- `crates/core/tests/fd_sticky_chat.rs`
- `crates/core/tests/fd_queued_ask.rs`
- `crates/core/tests/fd_work_tree.rs`
- `crates/core/tests/waiting_handoffs.rs`

Size: Medium (Rust and, where a file under `app/` is listed, the face; any platform)

Done when:
1. A move off a braked pool with Qwen's URL and model set sends the summary request to the Qwen server with the Qwen model's name, and the packet carries the summary it answered.
2. In that move the gate was asked about the outgoing service and then about `qwen`, each once.
3. With `qwen_model: None`, or with `qwen` braked too, nothing is sent for the summary and the stored summary is carried, as before.
4. A move off a pool that may spend never asks the gate about `qwen` and sends the summary request to the outgoing model.
5. A chat that is on `qwen` and braked asks nothing of Qwen for its summary.
6. The seven test files differ only by the one line `qwen_model: None,`; `fd_summary_budget.rs`, `fd_summary_tally.rs` and `fd_answer.rs` pass.
7. SPEC.md's FD-6 row reads as `what` gives it; no other row changed.
8. Every `verify` command gives its expected result, and the `tools/ci.sh` part for what changed passes; the output is in the PR body.

Verify:
- `cargo test -p switchboard-core --test fd_summary_qwen` (fail-before)
- `tools/ci.sh rust` (pass)
- `tools/ci.sh lint` (pass)

Roadmap node: `roadmap/nodes/summary-qwen.json` (wave 14 of `ROADMAP.md`, "Build waves"). Made on 2026-12-25 from the owner's ruling of that day, number 8 (free local Qwen writes the summary when the outgoing pool may not spend), on the `unspecified:` gap `summary-skipped`.
