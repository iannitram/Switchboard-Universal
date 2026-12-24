What: WAIT-1: Claude handoffs not yet opened and IT tickets that need me are missing: `waiting::handoff_item` has no caller and `Source::ItTicket` is never built. IT: in `from_snapshots` (crates/core/src/waiting.rs), an open issue with both the `it` label (`it::IT_LABEL`) and `needs-ian` gives one item with `Source::ItTicket { number }`, action `Open ticket`, instead of the `NeedsMe` item. Handoffs, also in waiting.rs: `handoff_key(prompt)` = `ask-` plus a stable hex hash of the prompt (FNV-1a 64); `add_handoff(data_dir, prompt, now)` adds `handoff_item(key, <first line of the ask, at most 100 characters>, now)` to `LocalItems` and keeps the prompt in `<data>/waiting/handoffs.json` under `FileLock`; `open_handoff(data_dir, key)` removes both and returns the prompt. In `answer` (crates/core/src/frontdoor/answer.rs), both Claude handoff returns call `add_handoff` with the text the button copies (the reply's `packet`, else the message); `ChatReply` gets no new field and `handoff_id` stays as it is (locked tests). Add the Tauri command `handoff_opened { prompt?: string, id?: string }` returning the stored prompt or null, its `faces.rs` row (`LOCAL`, ui_only `a press of Open in Claude in the app (FD-8)`) and its `generate_handler!` entry. The Chat view calls it with `prompt` when its Open in Claude button is pressed; in the Waiting view the action of a `Handoff` item calls it with `id`, copies the returned prompt and re-reads. Update the `docs/code-map.md` line of each source file you change (find it by file name; line numbers move) and keep the code map tests green.

Where (change only these):
- `crates/core/src/waiting.rs`
- `crates/core/src/frontdoor/answer.rs`
- `crates/core/src/faces.rs`
- `app/src-tauri/src/commands.rs`
- `app/src-tauri/src/main.rs`
- `app/src/views/Chat.tsx`
- `app/src/views/Waiting.tsx`
- `crates/core/tests/waiting_handoffs.rs`
- `app/src/views/WaitingHandoff.test.tsx`
- `docs/code-map.md`

Locked tests (must pass unedited):
- `crates/core/tests/fd_answer.rs`
- `app/src/views/ChatHandoff.test.tsx`

Size: Medium (Rust and, where a file under `app/` is listed, the face; any platform)
Blocked by: #567

Done when:
1. An issue labelled `it` and `needs-ian` gives exactly one item, `Source::ItTicket`; `it` alone gives none; `needs-ian` alone is unchanged.
2. An ask routed to a Claude handoff (new thread or a moved open chat) adds one `Source::Handoff` item; the same ask twice still gives one.
3. `open_handoff` with that key removes the item and returns the prompt; a second call returns `None`.
4. Pressing Open in Claude in the Chat view calls `handoff_opened` with the copied prompt; the Waiting view's `Open in Claude` calls it with the item's handoff id and copies what comes back.
5. A dry run adds no item.
6. `fd_answer.rs`, `fd_headless.rs`, `waiting_local.rs`, `waiting_snapshot.rs`, `faces_registry.rs`, `face_parity.rs`, `ChatHandoff.test.tsx` and `Waiting.test.tsx` pass unedited.
7. Every `verify` command gives its expected result, and the `tools/ci.sh` part for what changed passes; the output is in the PR body.

Verify:
- `cargo test -p switchboard-core --test waiting_handoffs` (fail-before)
- `cd app && npm test -- WaitingHandoff` (fail-before)
- `tools/ci.sh rust` (pass)
- `tools/ci.sh app` (pass)
- `tools/ci.sh face` (pass)

Roadmap node: `roadmap/nodes/waiting-handoffs-it.json` (wave 7 of `ROADMAP.md`, "Build waves"). Found by the 2026-12-23 Spec check: the Must's code is written and tested but no face calls it, or the two sides disagree.
