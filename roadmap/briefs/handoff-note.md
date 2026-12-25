What: WAIT-1, FD-8. When a Claude handoff cannot be added to Waiting on you (the list or the kept prompts do not read or cannot be written), the ask still goes on and only stderr gets a line, which the window never shows. My ruling of 2026-12-25: the chat reply carries one extra line, `This handoff could not be added to Waiting on you: <reason>`, in the window, the CLI and MCP. (1) crates/core/src/frontdoor/answer.rs: `ChatReply` gains, as its last field (after `claude_label`), `#[serde(skip_serializing_if = "Option::is_none")] pub handoff_note: Option<String>` (doc: WAIT-1, set when this turn's Claude handoff could not be added to Waiting on you; the line the chat shows). The private `fn listed(added: Result<(), CoreError>)` now returns `Option<String>`: `None` for `Ok(())`, and for `Err(e)` exactly `Some(format!("This handoff could not be added to Waiting on you: {e}"))`; its `eprintln!` goes (the reply says it now) and its doc comment says the reply carries the line. The store's error names the file and never the prompt. `listed` has two callers, both in `answer`: the handoff outside a chat returns `Ok(ChatReply { handoff_note: listed(add_handoff(..)), ..route_alone(route) })`; the moved chat keeps `let note = listed(add_chat_handoff(..));` where the call is today and its reply gets `handoff_note: note`. Two replies are built field by field and each gets `handoff_note: None`: the one in `route_alone` and the one at the end of `answer`. The replies made with `..route_alone(..)` (`hold`, and the dry run in crates/core/src/frontdoor/ask.rs) need no new line. (2) app/src-tauri/src/chat_held_tests.rs builds a `ChatReply` field by field: it gets the one line `handoff_note: None,` and nothing else. (3) crates/cli/src/cli_frontdoor.rs, `ask_text`: after the last `line(..)` call (`line("handoff", &reply.handoff);`) and before the `for (name, body)` loop, add `if let Some(note) = &reply.handoff_note { lines.push(terminal_safe(note)); }`: the line is printed as it is, with no name before it. MCP's `ask` answers with the same text and the same JSON (`run_call`), so it needs no change. (4) app/src/views/Chat.tsx: the reply type gains `handoff_note?: string;` after `claude_label` (comment: WAIT-1, this handoff could not be added to Waiting on you; the line to show), and after the `data-part="fallback"` line (after the `summary-note` line too) the view renders `{route?.handoff_note && <p role="alert" data-part="handoff-note">{route.handoff_note}</p>}`. Write the tests first. The new file crates/core/tests/fd_handoff_note.rs copies the `Fake` transport and the `data_dir`, `answer` and `claude` helpers of crates/core/tests/waiting_handoffs.rs (that file is locked). It makes the list unreadable the way that file's test `a_waiting_list_that_does_not_read_does_not_fail_the_handoff` does, by writing the text `[1, 2` to `<data>/waiting/local.json` after making the `waiting` folder: that fails the same way on Windows, Mac and Linux (no file permission is used). One new test goes at the end of crates/cli/tests/frontdoor_cli.rs, `a_handoff_that_cannot_be_listed_says_so`: `let w = world("unlisted");`, the same `[1, 2` written to `w.data.join("waiting/local.json")`, then `w.run(&pm(&["ask", "ask Claude about worktrees"]))` and `w.run(&pm(&["--json", "ask", "ask Claude about worktrees"]))`; no other line of that file changes. The new face test is app/src/views/ChatHandoffNote.test.tsx (app/src/views/ChatFallback.test.tsx is the model). Update the `docs/code-map.md` line of each source file you change (find it by file name; line numbers move; a line stays under 400 bytes) and keep the code map tests green.

Where (change only these):
- `crates/core/src/frontdoor/answer.rs`
- `crates/cli/src/cli_frontdoor.rs`
- `app/src/views/Chat.tsx`
- `app/src/views/ChatHandoffNote.test.tsx`
- `app/src-tauri/src/chat_held_tests.rs`
- `crates/core/tests/fd_handoff_note.rs`
- `crates/cli/tests/frontdoor_cli.rs`
- `docs/code-map.md`

Locked tests (must pass unedited, except where "What" names an edit):
- `crates/cli/tests/frontdoor_cli.rs`
- `app/src-tauri/src/chat_held_tests.rs`
- `crates/core/tests/waiting_handoffs.rs`
- `crates/cli/tests/mcp_frontdoor.rs`
- `app/src/views/ChatFallback.test.tsx`

Size: Medium (Rust and, where a file under `app/` is listed, the face; any platform)

Done when:
1. A Claude handoff outside a chat, with `waiting/local.json` holding `[1, 2`: the reply's `handoff_note` starts with `This handoff could not be added to Waiting on you: ` and names `local.json`; its pick is still the Claude handoff; its JSON has the key `handoff_note`.
2. A chat moved to Claude in the same state: `handoff_note` is set the same way and the reply still carries its `packet`.
3. The note holds none of the ask's words (ask `plan the secret rewrite`; the note does not contain `secret`).
4. A handoff that is listed, an answered turn and a queued ask have `handoff_note: None`, and their JSON has no such key.
5. `switchboard ask` for that handoff exits 0 and prints one line that starts `This handoff could not be added to Waiting on you: `; with `--json` the object has `handoff_note`. Stderr no longer has the line `this Claude handoff is not in Waiting on you`.
6. The Chat view shows the note in an element with `data-part="handoff-note"` and `role="alert"`, and shows no such element without it.
7. `chat_held_tests.rs` differs only by `handoff_note: None,`; `frontdoor_cli.rs` only by the new test; `waiting_handoffs.rs`, `fd_summary_qwen.rs`, `mcp_frontdoor.rs` and the other Chat face tests pass unedited.
8. Every `verify` command gives its expected result, and the `tools/ci.sh` part for what changed passes; the output is in the PR body.

Verify:
- `cargo test -p switchboard-core --test fd_handoff_note` (fail-before)
- `cd app && npm test -- ChatHandoffNote` (fail-before)
- `cargo test -p switchboard-cli --test frontdoor_cli` (pass)
- `tools/ci.sh rust` (pass)
- `tools/ci.sh app` (pass)
- `tools/ci.sh face` (pass)

Roadmap node: `roadmap/nodes/handoff-note.json` (wave 14 of `ROADMAP.md`, "Build waves"). Made on 2026-12-25 from the owner's ruling of that day, number 28 (one extra line in the chat reply, in the window, CLI and MCP), on the `unspecified:` gap `handoff-list-failure`.
