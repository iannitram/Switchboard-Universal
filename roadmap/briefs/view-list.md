What: SHELL-1: the window has seven views: Sky, Waiting on you, Reports, Budget, Chat, Loadout and Settings (`VIEWS` in app/src/views/index.ts, the tab order). Three places still tell an older list. (1) app/src-tauri/src/commands.rs, `views()`: add `"Loadout"` between `"Chat"` and `"Settings"`, so it answers the seven in tab order. (2) app/src-tauri/src/commands_tests.rs is a locked test that pins that list; change only the test `views_end_with_settings`: its expected `vec!` gains `"Loadout"` between `"Chat"` and `"Settings"`. (3) app/src-tauri/src/main.rs, the file's first comment (it wraps over two lines): `draws the Sky, Waiting on you, Reports, Budget and Chat views` becomes `draws the Sky, Waiting on you, Reports, Budget, Chat, Loadout and Settings views`. (4) app/src/App.tsx, the comment above the window: `SHELL-1: one window with the Sky, Waiting on you, Reports, Budget and Chat views.` becomes `SHELL-1: one window with the Sky, Waiting on you, Reports, Budget, Chat, Loadout and Settings views.` The face does not call `views` (the code map says so), so nothing on screen changes. The command's name and its row in `crates/core/src/faces.rs` stay, and `crates/core/tests/faces_registry.rs` is not touched: it pins the commands' names, not what `views` answers. This node comes after `sky-lost-warnings` only because both change commands.rs. Update the `docs/code-map.md` line of each source file you change (find it by file name; line numbers move; a line stays under 400 bytes) and keep the code map tests green.

Where (change only these):
- `app/src-tauri/src/commands.rs`
- `app/src-tauri/src/commands_tests.rs`
- `app/src-tauri/src/main.rs`
- `app/src/App.tsx`
- `docs/code-map.md`

Locked tests (must pass unedited):
- `crates/core/tests/faces_registry.rs`

Size: Easy (Rust and, where a file under `app/` is listed, the face; any platform)

Done when:
1. `views()` answers `["Sky", "Waiting on you", "Reports", "Budget", "Chat", "Loadout", "Settings"]`, the keys of `VIEWS` in app/src/views/index.ts in their order.
2. `commands_tests.rs` differs from before by the one added string.
3. `grep -c 'Budget and Chat views' app/src-tauri/src/main.rs app/src/App.tsx` prints 0 for both files.
4. `tools/ci.sh app` and `tools/ci.sh face` pass; `faces_registry.rs` and `face_parity.rs` pass unedited.
5. Every `verify` command gives its expected result, and the `tools/ci.sh` part for what changed passes; the output is in the PR body.

Verify:
- `test "$(cat app/src-tauri/src/main.rs app/src/App.tsx | grep -c 'Budget and Chat views')" -eq 0` (fail-before)
- `tools/ci.sh app` (pass)
- `tools/ci.sh face` (pass)

Roadmap node: `roadmap/nodes/view-list.json` (wave 12 of `ROADMAP.md`, "Build waves"). Made on 2026-12-24 from the `unspecified:` gap `view-list`, after reading the code: no ruling of the owner's is needed to build it.

## Qwen brief
Expectation: the "Done when" list above, item by item.
Code map snippet:
```
`app/src-tauri/src/commands.rs` · present · SHELL-1, SHELL-3: the Tauri commands, the face's door into the core, each answering JSON or `{ error: { command, lines } }` (`handoff_opened` takes an opened Claude handoff out of Waiting on you); `views` and `budget_refresh` have no caller in the face.
`app/src-tauri/src/main.rs` · present · SHELL-1: the Tauri app's entry: opens the one window, registers the commands and starts the satellite, budget refresh, GitHub poll (with the autopilot passes) and loadout threads.
`app/src/App.tsx` · present · SHELL-1, SHELL-3, FD-12: the window (`App`): the view tabs, the settings status line, the error banner with the warning line above it, the Report bug button and the held Chat request.
```
