What: WAIT-1, FD-8. A handoff's item shows the first line of the ask to every role that can read Waiting on you. My ruling of 2026-12-25: the item's text is neutral. In crates/core/src/waiting.rs: (1) `handoff_item` loses its `summary` parameter and becomes `pub fn handoff_item(handoff_id: &str, at: UnixSeconds) -> Item`; its `what` is exactly `Open a Claude handoff`; `why`, `source`, `link`, `action` and `since` are as today. Its doc comment says the ask's words are not shown. (2) `keep_handoff` calls `handoff_item(key, now)`; delete `ask_line` (nothing else calls it) and any unit test of it inside waiting.rs. The prompt is still kept in `waiting/handoffs.json` and `open_handoff` still returns it. (3) The tests that pin the old text change, and only in these ways. Edit them first and see them fail. crates/core/tests/waiting_local.rs: the two calls `handoff_item("h-42", "Plan the backup restore", NOW)` and `handoff_item("h-1", "First ask", NOW)` lose their middle argument, as does any other call of it in that file, and the expected `what` on line 51 becomes `Open a Claude handoff`. crates/core/tests/auto_merge_pass.rs: the call `handoff_item("h-1", "a handoff", 50)` loses its middle argument. crates/core/tests/waiting_handoffs.rs: every expected `what` that starts `Open the Claude handoff: ` becomes `Open a Claude handoff`; the test that checks the 100-character cut and the test that checks a moved chat's ask line now assert that `what` is `Open a Claude handoff` and that it holds none of the ask's words; where two items were told apart by their `what`, tell them apart by `link` (`handoff:<id>`) or by `since`. app/src/views/WaitingHandoff.test.tsx: the fixture's `what` becomes `Open a Claude handoff`; nothing else in that file changes. No assertion is removed without one that replaces it. Update the `docs/code-map.md` line of each source file you change (find it by file name; line numbers move; a line stays under 400 bytes) and keep the code map tests green.

Where (change only these):
- `crates/core/src/waiting.rs`
- `crates/core/tests/waiting_local.rs`
- `crates/core/tests/waiting_handoffs.rs`
- `crates/core/tests/auto_merge_pass.rs`
- `app/src/views/WaitingHandoff.test.tsx`
- `docs/code-map.md`

Locked tests (must pass unedited, except where "What" names an edit):
- `crates/core/tests/waiting_handoffs.rs`
- `crates/core/tests/waiting_local.rs`
- `crates/core/tests/auto_merge_pass.rs`
- `app/src/views/WaitingHandoff.test.tsx`

Size: Medium (Rust and, where a file under `app/` is listed, the face; any platform)

Done when:
1. `handoff_item("h-1", 50).what` is `Open a Claude handoff`, and its link is `handoff:h-1`.
2. After `add_handoff(data, "secret plan words", now)`, no field of the item in the local list holds `secret`, and `open_handoff` still returns the whole prompt.
3. Two handoffs give two items with the same `what` and different links.
4. `grep -rn 'Open the Claude handoff' crates app/src` finds nothing; `grep -c 'fn ask_line' crates/core/src/waiting.rs` is 0.
5. The edits to `waiting_local.rs`, `waiting_handoffs.rs`, `auto_merge_pass.rs` and `WaitingHandoff.test.tsx` are only the ones `what` lists.
6. Every `verify` command gives its expected result, and the `tools/ci.sh` part for what changed passes; the output is in the PR body.

Verify:
- `! grep -rqn 'Open the Claude handoff' crates app/src` (fail-before)
- `cargo test -p switchboard-core --test waiting_handoffs --test waiting_local --test auto_merge_pass` (pass)
- `cd app && npm test -- WaitingHandoff` (pass)
- `tools/ci.sh rust` (pass)
- `tools/ci.sh face` (pass)

Roadmap node: `roadmap/nodes/handoff-neutral.json` (wave 14 of `ROADMAP.md`, "Build waves"). Made on 2026-12-25 from the owner's ruling of that day, number 7 (neutral item text, not the ask's words), on the `unspecified:` gap `handoff-items`.
