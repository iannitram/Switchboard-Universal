What: GH-3. The window's `confirm_guarded` command holds the window's GitHub lock for the whole confirm, so a restore that pushes for minutes makes the poll, Refresh and the autopilot's passes wait, and waits for them before it starts. The lock is there for one thing: a poll read that began before the write must not be stored over the re-read that follows the write. Holding it only around that re-read does the same: a tick that began earlier holds the lock until it has stored, and the re-read then stores after it. (1) crates/core/src/confirm.rs: add `pub type Around<'a> = &'a dyn Fn(&mut dyn FnMut() -> Result<(), CoreError>) -> Result<(), CoreError>;` (doc: runs the re-read it is given, once, inside whatever it holds) and `pub fn confirm_into_around(settings: &Settings, data_dir: &Path, text: &str, typed: &str, into: Option<&str>, caller: &Caller, around: Around<'_>) -> Result<Done, CoreError>`: the body `confirm_into` has today, except that its `after_write` closure runs the read inside `around`: `|repo: &str| around(&mut || { <today's body: the token, the transport, `live::after_write(..)`> })`. `confirm_into` keeps its signature and becomes `confirm_into_around(.., &|reread| reread())`. Also add `pub fn reread_around<'a>(around: Around<'a>, reread: &'a dyn Fn(&str) -> Result<(), CoreError>) -> impl Fn(&str) -> Result<(), CoreError> + 'a`, giving `move |repo| around(&mut || reread(repo))`, and build `after_write` in `confirm_into_around` with it, so the wiring is one function a test can call. (2) app/src-tauri/src/commands.rs: add `pub fn confirm_guarded_around_at(settings_path, data, text, said, into, cwd, around: switchboard_core::confirm::Around<'_>)` with the body of `confirm_guarded_into_at` calling `confirm_into_around`; `confirm_guarded_into_at` keeps its signature and calls it with `&|reread| reread()`. In the command `confirm_guarded`, delete the line `let _held = state.github.lock()...;` that comes before the confirm and call `confirm_guarded_around_at(.., &|reread| { let _held = state.github.lock().unwrap_or_else(|p| p.into_inner()); reread() })`. Its doc comment says the lock is held only while the repo is re-read. The `snapshot` event is sent as today. Write the test first in the new file crates/core/tests/confirm_around.rs, through `confirm_into_reading` with `reread_around` as its `after_write`: the `Fake` actions of crates/core/tests/confirm_reread.rs are the model (copied; that file is locked), with one shared list that the action, the `around` (on entry and on exit) and the re-read each push a word to. Update the `docs/code-map.md` line of each source file you change (find it by file name; line numbers move; a line stays under 400 bytes) and keep the code map tests green.

Where (change only these):
- `crates/core/src/confirm.rs`
- `app/src-tauri/src/commands.rs`
- `crates/core/tests/confirm_around.rs`
- `docs/code-map.md`

Locked tests (must pass unedited, except where "What" names an edit):
- `crates/core/tests/confirm_reread.rs`
- `crates/core/tests/confirm_guarded.rs`
- `app/src-tauri/src/confirm_guarded_tests.rs`
- `app/src-tauri/src/snapshot_event_tests.rs`

Size: Hard (Rust and, where a file under `app/` is listed, the face; any platform)

Done when:
1. For a confirmed archive the order recorded is: the action, `around` entered, the re-read, `around` left.
2. For a restore over the live repo the same, once for the whole pass and once for the held pass.
3. A refusal, and a restore into a new repo, never enter `around`.
4. An error from the re-read comes back through `around` unchanged, and `around` is left before `confirm_into_reading` returns.
5. `confirm_guarded` in commands.rs takes `state.github` only inside the closure it passes: `grep -c 'state.github.lock' app/src-tauri/src/commands.rs` is the same number as before.
6. `confirm_reread.rs`, `confirm_guarded.rs`, `confirm_guarded_tests.rs` and `snapshot_event_tests.rs` pass unedited.
7. Every `verify` command gives its expected result, and the `tools/ci.sh` part for what changed passes; the output is in the PR body.

Verify:
- `cargo test -p switchboard-core --test confirm_around` (fail-before)
- `tools/ci.sh rust` (pass)
- `tools/ci.sh app` (pass)

Roadmap node: `roadmap/nodes/confirm-lock-scope.json` (wave 15 of `ROADMAP.md`, "Build waves"). Made on 2026-12-25 from the `unspecified:` gap `confirm-lock-scope`; no ruling of the owner's was needed.

## Qwen brief
- Target tier: hard (`Gemini Neon (High)`).
- Expectation: the "Done when" list above, item by item (see `ROADMAP.md` "Surgical Wave & Unit Specifications" for full contracts and guardrails).
- Code map snippet:
```
`crates/core/src/confirm.rs` · present · CORE-3, BAK-3, GH-3: confirms or drops Waiting archive/restore requests (`guarded_request`, `confirm`, `confirm_into`, `confirm_into_around`, `reread_around`, `confirm_into_reading`, `drop_request`, `HeldRecords`).
`app/src-tauri/src/commands.rs` · present · SHELL-1, SHELL-3: Tauri commands into the core; `confirm_guarded` holds the GitHub lock only around the post-write re-read (`confirm_guarded_around_at`) and sends `snapshot`.
```
