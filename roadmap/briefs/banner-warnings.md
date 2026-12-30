What: CORE-2. The "Left out" line above the error banner repeats each snapshot warning the Sky and Waiting on you already show, and to build it every view change reads every snapshot. My ruling of 2026-12-25: warnings show only inside each view. In app/src-tauri/src/commands.rs, `fleet_errors_reply`: when the errors folder is set and not behind, read `read::errors::recorded(data)` alone, never `read::errors::load(data)`: on `Ok((kept, warnings))` the reply's `errors` are `kept.errors` as rows and its `warnings` are those warnings (only the errors file's own `N line(s) did not read`); on `Err(e)` print the `fleet errors: {e}; showing this session's` line and fall through to this session's log, as today. The reply keeps its two keys, `errors` and `warnings`. Update the doc comments of `fleet_errors_reply` and `fleet_errors`: the banner's line names only what the errors file left out; a snapshot that does not read is named in the views that read snapshots. app/src/App.tsx is not changed. Write the test first in the new file app/src-tauri/src/fleet_errors_banner_tests.rs, declared at the end of commands.rs after the last test module as `#[cfg(test)] #[path = "fleet_errors_banner_tests.rs"] mod fleet_errors_banner_tests;` (app/src-tauri/src/fleet_errors_disk_tests.rs is the model for an `AppState` over a temp data folder and is locked). Update the `docs/code-map.md` line of each source file you change (find it by file name; line numbers move; a line stays under 400 bytes) and keep the code map tests green.

Where (change only these):
- `app/src-tauri/src/commands.rs`
- `app/src-tauri/src/fleet_errors_banner_tests.rs`
- `docs/code-map.md`

Locked tests (must pass unedited, except where "What" names an edit):
- `app/src-tauri/src/fleet_errors_disk_tests.rs`
- `app/src-tauri/src/commands_tests.rs`
- `app/src/AppWarning.test.tsx`

Size: Medium (Rust and, where a file under `app/` is listed, the face; any platform)

Done when:
1. With a readable errors file and a snapshot file in `<data>/snapshot/` that does not parse, `fleet_errors_reply` has no warnings and lists the recorded errors.
2. With a damaged line in the errors file it has one warning, naming the errors file.
3. With a `snapshot` entry that is a file, not a folder (so the snapshots cannot be listed), the reply is still the recorded errors and no warning.
4. The reply's JSON keys are `errors` and `warnings`.
5. `grep -c 'read::errors::load' app/src-tauri/src/commands.rs` is 0.
6. `fleet_errors_disk_tests.rs`, `commands_tests.rs` and the face test `AppWarning.test.tsx` pass unedited.
7. Every `verify` command gives its expected result, and the `tools/ci.sh` part for what changed passes; the output is in the PR body.

Verify:
- `cargo test -p switchboard-app fleet_errors_banner_tests 2>&1 | grep -q 'fleet_errors_banner_tests::.* ok'` (fail-before)
- `tools/ci.sh app` (pass)

Roadmap node: `roadmap/nodes/banner-warnings.json` (wave 15 of `ROADMAP.md`, "Build waves"). Made on 2026-12-25 from the owner's ruling of that day, number 12 (warnings only inside each view; out of the top banner), on the `unspecified:` gap `banner-warnings`.

## Qwen brief
- Target tier: medium (`Gemini Helium (High)` / local `Qwen4-35B-A3B`).
- Expectation: the "Done when" list above, item by item (see `ROADMAP.md` "Surgical Wave & Unit Specifications" for full contracts and guardrails).
- Code map snippet:
```
`app/src-tauri/src/commands.rs` · present · SHELL-1, SHELL-3: Tauri commands into the core (`fleet_errors` reading `read::errors::recorded` only, `handoff_opened`, `confirm_guarded`); `views` and `budget_refresh` have no caller in the face.
```
