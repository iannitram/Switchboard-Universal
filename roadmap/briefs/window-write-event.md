What: GH-3: the sky reflects a write within seconds. After a confirmed archive or restore the core re-reads the repo (`confirm::confirm_into`), but the window sends no `snapshot` event, so the Sky and Waiting on you show the new state only at the next poll; and the confirm does not hold the lock the poll thread holds (`AppState.github`), so a poll read that began before the write can store its older answer over the re-read. In app/src-tauri/src/commands.rs: (1) add `pub fn repos_written(text: &str) -> Vec<String>`: the last word of `text` (split on whitespace) as a one-item list when it is one `owner/name` (exactly one `/`, with a non-empty part on each side), else an empty list (a request's text ends in ` to archive <repo>` or ` to restore over <repo>`). (2) add `pub fn repos_merged(reports: &[switchboard_core::autopilot::run::PassReport]) -> Vec<String>`: the `repo` of every row in every report's `merged`, each repo once, in the order met. (3) in the command `confirm_guarded`, take the lock before the confirm runs (`let _held = state.github.lock().unwrap_or_else(|p| p.into_inner());`, as `refresh_all` does) and drop it when the confirm has returned; then, whether the confirm answered `Ok` or `Err` (a restore may have written before it failed), `let _ = app.emit(switchboard_core::github::live::SNAPSHOT_EVENT, repos_written(&text));` (import `tauri::Emitter`), and return the confirm's result unchanged. `drop_guarded` writes nothing to GitHub and stays as it is. (4) in app/src-tauri/src/main.rs, `autopilot_after_poll`: once `run_poll_passes` has answered and the lock is dropped, `let merged = commands::repos_merged(&reports);` and, when it is not empty, `let _ = handle.emit(live::SNAPSHOT_EVENT, merged);`, before the reports are printed. Write the tests first in the new file app/src-tauri/src/snapshot_event_tests.rs, taken in at the end of commands.rs with `#[cfg(test)] #[path = "snapshot_event_tests.rs"] mod snapshot_event_tests;` (a `_tests.rs` file needs no code map line). The face needs no change: `Sky.tsx` and `Waiting.tsx` read again on every `snapshot` event, whatever it carries. No Tauri command is added, so `crates/core/src/faces.rs` and `crates/core/tests/faces_registry.rs` are not touched. A read in another process (the CLI's `refresh`, a headless pass) can still store over the re-read: that waits on the node `state-file-locks` and is not part of this one. Update the `docs/code-map.md` line of each source file you change (find it by file name; line numbers move; a line stays under 400 bytes) and keep the code map tests green.

Where (change only these):
- `app/src-tauri/src/commands.rs`
- `app/src-tauri/src/main.rs`
- `app/src-tauri/src/snapshot_event_tests.rs`
- `docs/code-map.md`

Locked tests (must pass unedited):
- `app/src-tauri/src/confirm_guarded_tests.rs`
- `app/src-tauri/src/commands_tests.rs`

Size: Medium (Rust and, where a file under `app/` is listed, the face; any platform)

Done when:
1. `repos_written("the CLI asked to archive owner/app")` and `repos_written("MCP asked to restore over owner/app")` are both `["owner/app"]`; a text whose last word has no `/`, has two, or has an empty side gives an empty list, and so does an empty text.
2. `repos_merged` over two reports, the first with merged rows for `o/a` and `o/b` and the second with `o/a` again, is `["o/a", "o/b"]`; over reports with no merged row it is empty.
3. A test reads commands.rs as text (`include_str!("commands.rs")`) and finds, between `pub fn confirm_guarded(` and `pub fn drop_guarded_at(`, both `state.github.lock()` and `SNAPSHOT_EVENT`.
4. A test reads main.rs as text (`include_str!("main.rs")`) and finds `commands::repos_merged(` once and `emit(live::SNAPSHOT_EVENT` twice.
5. `confirm_guarded` returns exactly what `confirm_guarded_into_at` returned; `confirm_guarded_tests.rs` and `commands_tests.rs` pass unedited.
6. Every `verify` command gives its expected result, and the `tools/ci.sh` part for what changed passes; the output is in the PR body.

Verify:
- `cargo test -p switchboard-app snapshot_event 2>&1 | grep -q 'snapshot_event_tests::.* ok'` (fail-before)
- `tools/ci.sh app` (pass)

Roadmap node: `roadmap/nodes/window-write-event.json` (wave 8 of `ROADMAP.md`, "Build waves"). Made on 2026-12-24 from the `unspecified:` gap `write-refresh-window`, after reading the code: no ruling of the owner's is needed to build it.
