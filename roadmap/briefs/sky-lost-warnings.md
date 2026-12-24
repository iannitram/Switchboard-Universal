What: GH-1, SHELL-3. With only snapshot files that do not read, `read::sky::load` answers no model and the warnings that name those files; the Tauri command `sky` (app/src-tauri/src/commands.rs) turns no model into the error `no snapshot yet` and the warnings are lost, so the Sky view shows no `Left out` line. The CLI already prints them before its refusal. (1) commands.rs: `FaceError` gains `#[serde(skip_serializing_if = "Vec::is_empty")] pub warnings: Vec<Warning>`, empty in `FaceError::new`, so every other error serializes as before (`{ command, lines }`). Add `pub fn sky_reply(answer: SkyAnswer) -> Result<SkyReply, FaceError>`: a model gives the `SkyReply` as today; no model gives what `FaceError::new("sky", &CoreError::GitHub("no snapshot yet".into()))` gives, with `warnings: answer.warnings`. The command `sky` ends in `.map_err(|e| FaceError::new("sky", &e)).and_then(sky_reply)`. (2) app/src/core.ts: `CoreError` gains `warnings?: Warning[]`, and `call` copies `err.warnings` into the error it returns when the thrown object has one; the key is left out when it has none, so the error objects the locked tests compare stay equal. (3) app/src/views/Sky.tsx, the branch `if (answer && "error" in answer)`: render `<WarningLine warnings={error.warnings ?? []} />` first, above `<Empty view="Sky" />`. Write the tests first: the new file app/src-tauri/src/sky_refusal_tests.rs (taken in at the end of commands.rs like the other `_tests.rs` files; it needs no code map line) and the new file app/src/views/SkyLostWarning.test.tsx (mock the core as app/src/views/SkyWarning.test.tsx does). No command is added or renamed, so `crates/core/src/faces.rs` and `crates/core/tests/faces_registry.rs` are not touched. This node comes after `window-write-event` only because both change commands.rs. Update the `docs/code-map.md` line of each source file you change (find it by file name; line numbers move; a line stays under 400 bytes) and keep the code map tests green.

Where (change only these):
- `app/src-tauri/src/commands.rs`
- `app/src-tauri/src/sky_refusal_tests.rs`
- `app/src/core.ts`
- `app/src/views/Sky.tsx`
- `app/src/views/SkyLostWarning.test.tsx`
- `docs/code-map.md`

Locked tests (must pass unedited):
- `app/src-tauri/src/sky_ledger_tests.rs`
- `app/src/views/SkyWarning.test.tsx`

Size: Medium (Rust and, where a file under `app/` is listed, the face; any platform)

Done when:
1. `sky_reply` over an answer with no model and one warning is `Err` with `command == "sky"`, the `lines` of `FaceError::new("sky", &CoreError::GitHub("no snapshot yet".into()))`, and that warning in `warnings`.
2. `serde_json::to_value` of a `FaceError` with no warnings has exactly the keys `command` and `lines`; with one warning it also has `warnings`.
3. `sky_reply` over an answer with a model is `Ok` and serializes with the model's fields and `warnings`, as before.
4. The Sky view, given the error `{ command: "sky", lines: ["GitHub: no snapshot yet"], warnings: [{ file: "/d/snapshot/o__a.json", reason: "bad" }] }`, shows `Left out:` with that file, the alert line and the Refresh button; given the same error without `warnings` it shows no `Left out:` line.
5. `sky_ledger_tests.rs`, `commands_tests.rs`, `SkyWarning.test.tsx`, `SkyRefresh.test.tsx` and `App.test.tsx` pass unedited.
6. Every `verify` command gives its expected result, and the `tools/ci.sh` part for what changed passes; the output is in the PR body.

Verify:
- `cargo test -p switchboard-app sky_refusal 2>&1 | grep -q 'sky_refusal_tests::.* ok'` (fail-before)
- `cd app && npm test -- SkyLostWarning` (fail-before)
- `tools/ci.sh app` (pass)
- `tools/ci.sh face` (pass)

Roadmap node: `roadmap/nodes/sky-lost-warnings.json` (wave 9 of `ROADMAP.md`, "Build waves"). Made on 2026-12-24 from the `unspecified:` gap `lost-warnings`, after reading the code: no ruling of the owner's is needed to build it.
