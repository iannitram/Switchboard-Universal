What: CORE-5, SKY-9. The window half of my ruling: I pick the repos in Settings. (1) app/src-tauri/src/commands.rs: `#[derive(Serialize)] pub struct ReposView { pub order: Vec<String>, pub updated_at: Option<i64>, pub note: Option<String> }` (doc on `note`: set by a save that took repos off the list, the line to show; `None` on a read and on a save that took none off; it serialises as `null` then); `pub fn repos_view(data: &Path) -> Result<ReposView, CoreError>` (`sky::priority::read`; no file is an empty order and `None`; `note` is always `None`); `pub fn save_repos(data: &Path, order: &[String], now: UnixSeconds) -> Result<ReposView, CoreError>`: `let removed = switchboard_core::github::live::pick(data, order, now)?;` (node `priority-unpick`: it writes the list and answers the repos this save took off), then `repos_view(data)` with its `note` set to `switchboard_core::github::live::taken_off_line(&removed)`. My ruling of 2026-12-25 (the third set): a save that takes a repo off the list says plainly that it is no longer read, shown or backed up weekly and that its stored data and backups stay on disk; the line is the core's, `Taken off the list: <the repos joined by `, `>. A repo off the list is no longer read, shown or backed up weekly; its stored data and its backups stay on disk.`, the same one `switchboard repos set` prints; and two commands, `#[tauri::command] pub fn repos_get(app: tauri::AppHandle) -> Result<ReposView, FaceError>` and `#[tauri::command] pub fn repos_save(app: tauri::AppHandle, order: Vec<String>) -> Result<ReposView, FaceError>`, which take the data folder from `app.path().app_data_dir()` as `confirm_guarded` does and name themselves in `FaceError::new`. (2) app/src-tauri/src/main.rs: add `commands::repos_get` and `commands::repos_save` to `generate_handler!`, after `commands::settings_save`. (3) crates/core/src/faces.rs: the rows `repos` and `repos_set` (node `priority-cli`) get their Tauri names: `Some("repos_get")` and `Some("repos_save")` in place of the first `None` of each. (4) crates/core/tests/faces_registry.rs pins the number of window commands: in `the_parsers_read_the_real_lists` change `assert_eq!(names.len(), 22, ...)` to 24. That is the only edit to that file. (5) New face file app/src/views/Repos.tsx exporting `Repos`: on mount `call<ReposView>("repos_get")`; a `<label>` with the text `Repos to watch` over a `<textarea>` holding one `owner/name` per line; the hint `One owner/name per line, most important first. A repo taken off the list is no longer read, shown or backed up weekly; its stored data and its backups stay on disk.`; a button `Save repos` that calls `repos_save` with `{ order }`, the lines trimmed and blank ones dropped; then `Saved` on success, or the error's lines in a `role="alert"` block as `Settings` shows them. When the save's answer has a `note` that is a non-empty string, the view shows it, as it is, right under `Saved` in `<p role="status" data-part="repos-note">{note}</p>`; it stays until the next press of `Save repos`, and a refused save and the first load show no such element. The face's type is `type ReposView = { order: string[]; updated_at: number | null; note?: string | null }`. An answer that is an error or has no `order` list shows an empty textarea (the tests of `Settings` answer every call with a settings view). app/src/views/Settings.tsx renders `<Repos />` as the last child of its loaded `<section>`, and nothing else in it changes. Write the tests first: the new file app/src-tauri/src/repos_tests.rs (declared at the end of commands.rs as `#[cfg(test)] #[path = "repos_tests.rs"] mod repos_tests;`) for `repos_view` and `save_repos` over a temp folder, and the new face test app/src/views/Repos.test.tsx (app/src/views/Settings.test.tsx is the model for mocking `call`). docs/code-map.md gains a line for `app/src/views/Repos.tsx`. Update the `docs/code-map.md` line of each source file you change (find it by file name; line numbers move; a line stays under 400 bytes) and keep the code map tests green.

Where (change only these):
- `app/src-tauri/src/commands.rs`
- `app/src-tauri/src/main.rs`
- `app/src-tauri/src/repos_tests.rs`
- `crates/core/src/faces.rs`
- `crates/core/tests/faces_registry.rs`
- `app/src/views/Repos.tsx`
- `app/src/views/Repos.test.tsx`
- `app/src/views/Settings.tsx`
- `docs/code-map.md`

Locked tests (must pass unedited, except where "What" names an edit):
- `crates/core/tests/faces_registry.rs`
- `crates/core/tests/face_parity.rs`
- `app/src/views/Settings.test.tsx`

Size: Medium (Rust and, where a file under `app/` is listed, the face; any platform)

Done when:
1. `repos_view` of an empty data folder is an empty order and no time; after `save_repos(data, ["a/one"], now)` it is `["a/one"]` and `now`, and `priority.json` is in the folder.
2. `save_repos` with `a` as an entry is the core's refusal and writes nothing.
3. `save_repos(data, ["a/one", "b/two"], now)` then `save_repos(data, ["a/one"], now)`: the second answer's `note` is exactly `Taken off the list: b/two. A repo off the list is no longer read, shown or backed up weekly; its stored data and its backups stay on disk.`; the first answer's `note` and `repos_view`'s are `None`.
4. The `Repos` view shows the stored repos one per line; typing two lines and pressing `Save repos` calls `repos_save` with `{ order: ["a/one", "b/two"] }` and shows `Saved`.
5. A refused save shows the error's lines in an alert and keeps the typed text.
6. In the `Repos` view, a `repos_save` answer with a `note` shows that text, as it is, in the element with `data-part="repos-note"` and `role="status"`, under `Saved`; an answer with `note: null`, and a refused save, show no such element.
7. `faces_registry.rs` passes with the handler count at 24 and no other edit; `face_parity.rs` and `face_parity_mcp.rs` pass unedited.
8. `Settings.test.tsx` passes unedited; the code map has a line for `app/src/views/Repos.tsx`.
9. The hint under the textarea reads `One owner/name per line, most important first. A repo taken off the list is no longer read, shown or backed up weekly; its stored data and its backups stay on disk.`
10. Every `verify` command gives its expected result, and the `tools/ci.sh` part for what changed passes; the output is in the PR body.

Verify:
- `cargo test -p switchboard-app repos_tests 2>&1 | grep -q 'repos_tests::.* ok'` (fail-before)
- `cd app && npm test -- Repos` (fail-before)
- `tools/ci.sh rust` (pass)
- `tools/ci.sh app` (pass)
- `tools/ci.sh face` (pass)
- `tools/ci.sh lint` (pass)

Roadmap node: `roadmap/nodes/priority-settings.json` (wave 16 of `ROADMAP.md`, "Build waves"). Made on 2026-12-25 from the owner's ruling of that day, number 14 (repos picked in Settings), on the `unspecified:` gap `priority-source`. Changed on 2026-12-25 by the owner's second set of rulings that day, ruling 32: the hint under the list says a repo taken off it is no longer read or shown (node `priority-unpick` makes it so). Changed again that day by the third set, ruling 34: the save goes through `github::live::pick`, and the view shows the core's plain line naming each repo taken off (no longer read, shown or backed up weekly; stored data and backups stay on disk); the hint says the same.

## Qwen brief
- Target tier: medium (`Gemini Helium (High)` / `Gemini Neon (High)`).
- Expectation: the "Done when" list above, item by item (see `ROADMAP.md` "Surgical Wave & Unit Specifications" for full contracts and guardrails).
- Code map snippet:
```
`app/src/views/Repos.tsx` · present · CORE-5, SKY-9: `Repos`, the Settings picker for the repos to watch (`repos_get`, `repos_save`), showing the core's note when a save takes repos off the list.
`app/src/views/Settings.tsx` · present · CORE-5, SKY-9: the Settings view (`Settings`), showing the three paths, saving them, and rendering `Repos`.
```
