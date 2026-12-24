What: GH-1: each view shows the snapshot's age and the Refresh button reads now. Only the Sky does; app/src/views/Waiting.tsx does neither and ignores the `snapshot` event. In crates/core/src/waiting.rs add `pub fn snapshot_age_minutes(data_dir, now) -> Result<Option<i64>, CoreError>` (the oldest snapshot's age by `github::snapshot::age_minutes`, `None` with no snapshot), and make the Tauri `waiting` command return `{ items, ageMinutes }` (if `read::waiting::WaitingAnswer` already exists, add the field to it instead). The view reads either that object or a bare list, shows `snapshot N min old`, has a Refresh button that calls `refresh_all` then `waiting` (as `Refresh` in app/src/views/Sky.tsx does, with its error shown), and re-reads on each `snapshot` event (`listen(...).catch`, as Sky.tsx). It must still make only the one `waiting` call on load: the locked `Waiting.test.tsx` counts it. Update the `docs/code-map.md` line of each source file you change (find it by file name; line numbers move) and keep the code map tests green.

Where (change only these):
- `crates/core/src/waiting.rs`
- `app/src-tauri/src/commands.rs`
- `app/src/views/Waiting.tsx`
- `crates/core/tests/waiting_age.rs`
- `app/src/views/WaitingAge.test.tsx`
- `docs/code-map.md`

Locked tests (must pass unedited):
- `app/src/views/Waiting.test.tsx`
- `crates/core/tests/waiting_load.rs`

Size: Easy (Rust and, where a file under `app/` is listed, the face; any platform)

Done when:
1. `snapshot_age_minutes` over two snapshots returns the older one's age in minutes, and `None` over an empty data folder.
2. The view shows `snapshot 12 min old` for `{ items: [], ageMinutes: 12 }`, and no age line for a bare list or `ageMinutes: null`.
3. Pressing Refresh calls `refresh_all` and then `waiting` again; a `refresh_all` error is shown and the items stay.
4. A `snapshot` event makes the view call `waiting` again.
5. `Waiting.test.tsx`, `WaitingConfirm.test.tsx` and `crates/core/tests/waiting_load.rs` pass unedited.
6. Every `verify` command gives its expected result, and the `tools/ci.sh` part for what changed passes; the output is in the PR body.

Verify:
- `cargo test -p switchboard-core --test waiting_age` (fail-before)
- `cd app && npm test -- WaitingAge` (fail-before)
- `tools/ci.sh rust` (pass)
- `tools/ci.sh app` (pass)
- `tools/ci.sh face` (pass)

Roadmap node: `roadmap/nodes/waiting-age-refresh.json` (wave 7 of `ROADMAP.md`, "Build waves"). Found by the 2026-12-23 Spec check: the Must's code is written and tested but no face calls it, or the two sides disagree.

## Qwen brief
Expectation: the "Done when" list above, item by item.
Code map snippet:
```
`crates/core/src/waiting.rs` · present · WAIT-1, WAIT-2, WAIT-3: Waiting on you (`Item`, `Source`, `merge`, `LocalItems`, `priority_items`); `tick_caldav`, `handoff_item` and `carry` have no caller yet, and only tests call `load` and `load_at`.
`app/src/views/Waiting.tsx` · present · WAIT-1, CORE-3: the Waiting on you view (`Waiting`, `WaitingList`) and the confirm or drop step of a guarded request (`guardedRequest`, `shownItem`).
`app/src-tauri/src/commands.rs` · present · SHELL-1, SHELL-3: the Tauri commands, the face's door into the core, each answering JSON or `{ error: { command, lines } }`; `views` and `budget_refresh` have no caller in the face.
```
