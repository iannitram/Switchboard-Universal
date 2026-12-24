What: `settings::temp_path` (crates/core/src/settings.rs) names a temp file no save uses any more: `save` goes through `state_file::save`, which names its own. Its doc comment says it is kept only because `tests/settings_probe.rs` pins it. Delete it. (1) settings.rs: delete `pub fn temp_path`, its doc comment, the `static SAVE_SEQ` above it with its comment, and the import `use std::sync::atomic::{AtomicU64, Ordering};` (nothing else in the file uses them). Take `PathBuf` out of the `std::path` import only if the compiler then says it is unused. (2) crates/core/tests/settings_probe.rs is a locked probe; change only this: delete the test `two_temp_paths_for_one_file_differ_and_sit_beside_it` and take `temp_path` out of the line `use switchboard_core::settings::{load, save, temp_path, Settings};`. Every other test there stays as written. No other file names the function; `lock::temp_path` is another function and stays. Update the `docs/code-map.md` line of each source file you change (find it by file name; line numbers move; a line stays under 400 bytes) and keep the code map tests green.

Where (change only these):
- `crates/core/src/settings.rs`
- `crates/core/tests/settings_probe.rs`
- `docs/code-map.md`

Locked tests (must pass unedited):
- `crates/core/tests/settings_file.rs`

Size: Easy (Rust and, where a file under `app/` is listed, the face; any platform)

Done when:
1. `grep -c 'temp_path' crates/core/src/settings.rs crates/core/tests/settings_probe.rs` prints 0 for both files.
2. `grep -rn 'settings::temp_path\|SAVE_SEQ' crates app/src-tauri/src` finds nothing.
3. `settings_probe.rs` has one test fewer and no other change; `settings_file.rs` and `state_files_431.rs` pass unedited.
4. `tools/ci.sh rust` passes: clippy names no unused import.
5. Every `verify` command gives its expected result, and the `tools/ci.sh` part for what changed passes; the output is in the PR body.

Verify:
- `test "$(grep -c 'temp_path' crates/core/src/settings.rs)" -eq 0` (fail-before)
- `cargo test -p switchboard-core --test settings_probe` (pass)
- `tools/ci.sh rust` (pass)

Roadmap node: `roadmap/nodes/settings-temp-path.json` (wave 12 of `ROADMAP.md`, "Build waves"). Made on 2026-12-24 from the `unspecified:` gap `stale-mentions`, after reading the code: no ruling of the owner's is needed to build it.

## Qwen brief
Expectation: the "Done when" list above, item by item.
Code map snippet:
```
`crates/core/src/settings.rs` · present · CORE-5: the one settings file (pipeline repo clone, NextCloud backups folder, vault agents folder), read by every module that needs a path; `Settings::missing` names what is unset; `load` and `save` read and write it.
```
