What: FD-6. After `summary-qwen`, a move off a pool that may not spend still carries the earlier summary when local Qwen is not set, may not spend or cannot be reached, and nothing says so. (1) crates/core/src/frontdoor/answer.rs: `ChatReply` gains `#[serde(skip_serializing_if = "Option::is_none")] pub summary_note: Option<String>` after `fallback` (doc: FD-6, the one line the chat shows when a move carried the earlier summary because no model could write a new one). `rewrite_summary` tells its caller when it gave no summary because the outgoing pool may not spend (not when the summary was reused unchanged, and not when the outgoing pool may spend and its model could not be reached); the private `Move` carries that as a `bool`, and the reply of that move has `summary_note: Some(<text>)` with the text exactly `The summary was not rewritten: {service} may not spend now and local Qwen did not write it. The packet carries the summary from before.`, where `{service}` is the outgoing service's id. Every other `ChatReply` built in answer.rs and the one in crates/core/src/frontdoor/ask.rs has `summary_note: None` (those that use `..answer::route_alone(..)` need no new line). (2) app/src-tauri/src/chat_held_tests.rs builds a `ChatReply` field by field: it gets the one line `summary_note: None,` and nothing else. (3) crates/cli/src/cli_frontdoor.rs: after `line("fallback", &reply.fallback);` add `line("summary", &reply.summary_note);`. (4) app/src/views/Chat.tsx: the reply type gains `summary_note?: string;` (comment: FD-6, the earlier summary was carried), and right after the `data-part="fallback"` line the view renders `{route?.summary_note && <p role="status" data-part="summary-note">{route.summary_note}</p>}`. Write the tests first: one new test in crates/core/tests/fd_summary_qwen.rs (the file `summary-qwen` made) and the new face test app/src/views/ChatSummaryNote.test.tsx (app/src/views/ChatFallback.test.tsx is the model). Update the `docs/code-map.md` line of each source file you change (find it by file name; line numbers move; a line stays under 400 bytes) and keep the code map tests green.

Where (change only these):
- `crates/core/src/frontdoor/answer.rs`
- `crates/core/src/frontdoor/ask.rs`
- `crates/cli/src/cli_frontdoor.rs`
- `app/src/views/Chat.tsx`
- `app/src/views/ChatSummaryNote.test.tsx`
- `app/src-tauri/src/chat_held_tests.rs`
- `crates/core/tests/fd_summary_qwen.rs`
- `docs/code-map.md`

Locked tests (must pass unedited, except where "What" names an edit):
- `app/src-tauri/src/chat_held_tests.rs`
- `crates/core/tests/fd_summary_budget.rs`
- `crates/cli/tests/frontdoor_cli.rs`
- `app/src/views/ChatFallback.test.tsx`

Size: Medium (Rust and, where a file under `app/` is listed, the face; any platform)

Done when:
1. A move off a braked pool with `qwen_model: None` gives a reply whose `summary_note` is the text above with the outgoing service's id; its JSON has the key `summary_note`.
2. A move where Qwen wrote the summary, a move off a pool that may spend, and a turn with no move have no `summary_note`, and their JSON has no such key.
3. `switchboard ask` prints `summary: <the note>` for such a reply, after the `fallback` line's place.
4. The Chat view shows the note in an element with `data-part="summary-note"` and shows no such element without it.
5. `chat_held_tests.rs` differs only by `summary_note: None,`; `fd_summary_budget.rs`, `fd_summary_tally.rs`, `frontdoor_cli.rs`, `mcp_frontdoor.rs` and the Chat face tests pass unedited.
6. Every `verify` command gives its expected result, and the `tools/ci.sh` part for what changed passes; the output is in the PR body.

Verify:
- `grep -q 'pub summary_note' crates/core/src/frontdoor/answer.rs` (fail-before)
- `cd app && npm test -- ChatSummaryNote` (fail-before)
- `cargo test -p switchboard-core --test fd_summary_qwen` (pass)
- `tools/ci.sh rust` (pass)
- `tools/ci.sh app` (pass)
- `tools/ci.sh face` (pass)
- `tools/ci.sh lint` (pass)

Roadmap node: `roadmap/nodes/summary-note.json` (wave 14 of `ROADMAP.md`, "Build waves"). Made on 2026-12-25 from the owner's ruling of that day, number 8 (if Qwen is not up: today's behaviour plus one line in the chat), on the `unspecified:` gap `summary-skipped`.
