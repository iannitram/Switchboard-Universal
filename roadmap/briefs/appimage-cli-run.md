What: SHELL-1, CLI-1, MCP-1. With the `switchboard` binary inside the AppImage (node `appimage-cli-bundle`) there is still no way to reach it: an AppImage starts one program, the window app. The app now hands over: started with any argument it runs the `switchboard` binary that sits beside it with those arguments, and exits with its exit code; started with none it opens the window as today. So `Switchboard.AppImage sky` is `switchboard sky` and `Switchboard.AppImage mcp` is the MCP server. (1) app/src-tauri/src/commands.rs: add `pub fn cli_beside(exe: &Path, args: &[String]) -> Option<(PathBuf, Vec<String>)>`: `None` when `args` is empty; otherwise the path `<the folder of exe>/switchboard` (with `.exe` added on Windows, `cfg!(windows)`) and the arguments unchanged, and `None` when that file does not exist. (2) app/src-tauri/src/main.rs: at the very start of `main`, before anything of Tauri runs: take `std::env::args().skip(1)` as a list and `std::env::current_exe()`; when `commands::cli_beside` gives a path, run it with `std::process::Command::new(path).args(args).status()` (stdin, stdout and stderr inherited, which is the default) and `std::process::exit` with its code (1 when it has none, or when it could not be started, after one stderr line `switchboard: could not start the bundled command line: <error>`). When `cli_beside` gives `None` the window opens as today, whatever the arguments. (2b) tools/arch_lint.py: add `"app/src-tauri/src/main.rs"` to `SPAWN_ALLOWLIST` (reason: launches the bundled `switchboard` CLI beside the AppImage executable when started with arguments) and update `tools/arch_lint.py`'s line in `docs/code-map.md`. (3) SPEC.md, "Implementation decisions" only: the sentence `The AppImage bundles both.` becomes `The AppImage bundles both: started with arguments it runs the bundled `switchboard` with them (so the same file is the window, the CLI and `switchboard mcp`).` Write the test first in the new file app/src-tauri/src/cli_beside_tests.rs (declared at the end of commands.rs as `#[cfg(test)] #[path = "cli_beside_tests.rs"] mod cli_beside_tests;`), over a temp folder holding an empty file named as the binary is. By hand in the build container, with the output in the PR body: `<the AppImage> --version` prints the CLI's version and the AppImage with no argument opens the window. Update the `docs/code-map.md` line of each source file you change (find it by file name; line numbers move; a line stays under 400 bytes) and keep the code map tests green.

Where (change only these):
- `app/src-tauri/src/commands.rs`
- `app/src-tauri/src/main.rs`
- `app/src-tauri/src/cli_beside_tests.rs`
- `tools/arch_lint.py`
- `SPEC.md`
- `docs/code-map.md`

Locked tests (must pass unedited, except where "What" names an edit):
- `app/src-tauri/src/commands_tests.rs`
- `crates/core/tests/faces_registry.rs`

Size: Medium (Rust and, where a file under `app/` is listed, the face; any platform)

Done when:
1. `cli_beside(<dir>/app, &[])` is `None`.
2. With a file `<dir>/switchboard` (`switchboard.exe` on Windows), `cli_beside(<dir>/app, ["sky", "--json"])` is that path and the two arguments.
3. With no such file it is `None`, so a development build started with arguments still opens the window.
4. `main` calls `cli_beside` before `tauri::Builder`; the window's start is otherwise unchanged.
5. SPEC.md's sentence reads as `what` gives it, and no Must changed.
6. By hand in the container: `<the AppImage> --version` prints the CLI's version and exits 0; with no argument the window opens. The output is in the PR body.
7. `commands_tests.rs` and `faces_registry.rs` pass unedited.
8. Every `verify` command gives its expected result, and the `tools/ci.sh` part for what changed passes; the output is in the PR body.

Verify:
- `cargo test -p switchboard-app cli_beside_tests 2>&1 | grep -q 'cli_beside_tests::.* ok'` (fail-before)
- `tools/ci.sh app` (pass)
- `tools/ci.sh lint` (pass)

Roadmap node: `roadmap/nodes/appimage-cli-run.json` (wave 16 of `ROADMAP.md`, "Build waves"). Made on 2026-12-25 from the owner's ruling of that day, number 15 (so a download has the command line and the MCP server), on the `unspecified:` gap `appimage-cli`.

## Qwen brief
- Target tier: `medium` (`Gemini Neon (High)` / local `Qwen4-35B-A3B`).
- Expectation: the "Done when" list above, item by item, including `app/src-tauri/src/main.rs` in `tools/arch_lint.py` `SPAWN_ALLOWLIST`.
- Code map snippet:
```
`app/src-tauri/src/main.rs` · present · SHELL-1: the Tauri app's entry: hands over to a bundled `switchboard` CLI beside it when started with arguments (`cli_beside`), else opens the window and starts the background threads.
`app/src-tauri/src/commands.rs` · present · SHELL-1, SHELL-3: the Tauri commands into the core (`repos_get`, `repos_save`, `handoff_opened`, `cli_beside`, `confirm_guarded`); `views` and `budget_refresh` have no caller in the face.
`tools/arch_lint.py` · present · Enforces the React face I/O boundary (`invoke` only in `app/src/core.ts`), checks `Command::new` against `SPAWN_ALLOWLIST` (14 allowlisted files plus integration test dirs), and verifies or writes `docs/mcp-tools.md` (`--write-mcp-tools`).
```
