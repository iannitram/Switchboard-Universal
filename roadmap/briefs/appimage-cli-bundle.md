What: SHELL-1. The Spec says the AppImage bundles the `switchboard` binary (the CLI and `switchboard mcp`); the built file holds only the window app. My ruling of 2026-12-25: bundle the CLI inside. Tauri bundles an extra binary named in `bundle.externalBin`, which must exist as `<name>-<target triple>` when the bundle is built; so that a plain `cargo build` and CI do not need that file, the setting lives in a config file only the AppImage build passes. (1) New file app/src-tauri/tauri.appimage.conf.json holding exactly `{ "bundle": { "externalBin": ["binaries/switchboard"] } }`. app/src-tauri/tauri.conf.json is not changed. (2) .gitignore gains the line `/app/src-tauri/binaries/`. (3) tools/build-appimage.sh, after the `npm ci` step and before the Tauri build: `step cargo build --release -p switchboard-cli`; then copy the built binary to `src-tauri/binaries/switchboard-<host triple>` with `step install -D "$cli_bin" "src-tauri/binaries/switchboard-$triple"`, where `triple` is `$(rustc --print host-tuple)` (in a dry run, where nothing is run, the literal text `<host triple>`) and `cli_bin` is `switchboard` under the release folder of the target folder the script already works out for the bundle (move that working-out above the build steps; in a dry run with no `CARGO_TARGET_DIR` it is `../target/release/switchboard`). The Tauri build line gains ` --config src-tauri/tauri.appimage.conf.json` at its end. After the AppImage is found, the script prints one more line, `CLI inside: usr/bin/switchboard`. (4) tools/test_build_appimage.py pins the dry run's output in `DRY_RUN`: its steps become `+ cd app\n+ npm ci\n+ cargo build --release -p switchboard-cli\n+ install -D ../target/release/switchboard src-tauri/binaries/switchboard-<host triple>\n+ env NO_STRIP=1 APPIMAGE_EXTRACT_AND_RUN=1 npm run tauri -- build --bundles appimage --config src-tauri/tauri.appimage.conf.json\n` followed by the unchanged `AppImage: target/release/bundle/appimage/ (dry run, nothing built)` line. Edit only that constant, and add one test that the new config file parses and names `binaries/switchboard`. tools/test_build_appimage_target.py has a stand-in `npm`; give it a stand-in `cargo`, `rustc` and what else the new steps run, in the same way, and change its expectations only where the new steps add lines. Edit the tests first and see them fail. (5) By hand, inside the build container, with the output in the PR body (CI cannot build the AppImage): `tools/build-appimage.sh`, then `<the AppImage> --appimage-extract >/dev/null && squashfs-root/usr/bin/switchboard --version` prints the CLI's version. If the binary lands under another path in the bundle, say which in the PR and print that path instead. How the bundled CLI is run from the AppImage is the next node, `appimage-cli-run`. Update `tools/build-appimage.sh`'s entry line in `docs/code-map.md` and bump `Updated:` (also resolve relative `CARGO_TARGET_DIR` with `$(pwd)` and drop inherited `PWD` in `test_build_appimage_target.py`'s `run` helper).

Where (change only these):
- `tools/build-appimage.sh`
- `tools/test_build_appimage.py`
- `tools/test_build_appimage_target.py`
- `app/src-tauri/tauri.appimage.conf.json`
- `.gitignore`
- `docs/code-map.md`

Locked tests (must pass unedited, except where "What" names an edit):
- `tools/test_build_appimage.py`
- `tools/test_build_appimage_target.py`

Size: Medium (Rust and, where a file under `app/` is listed, the face; any platform)

Done when:
1. `tools/build-appimage.sh --dry-run` inside the container prints the five steps of `what` and the unchanged last line, and builds nothing.
2. `app/src-tauri/tauri.appimage.conf.json` parses as JSON and its `bundle.externalBin` is `["binaries/switchboard"]`; `tauri.conf.json` is unchanged and has no `externalBin`.
3. `git check-ignore app/src-tauri/binaries/switchboard-x86_64-unknown-linux-gnu` names the path.
4. `python3 -I -m unittest discover -s tools -p "test_build_appimage*.py"` passes; outside the container the script still refuses with exit 2.
5. By hand in the container: the extracted AppImage holds the `switchboard` binary and it prints its version; the output is in the PR body.
6. `tools/ci.sh rust` and `tools/ci.sh app` pass with no `binaries/` folder present.
7. Every `verify` command gives its expected result, and the `tools/ci.sh` part for what changed passes; the output is in the PR body.

Verify:
- `grep -q 'binaries/switchboard' app/src-tauri/tauri.appimage.conf.json` (fail-before)
- `python3 -I -m unittest discover -s tools -p "test_build_appimage*.py"` (pass)
- `tools/ci.sh lint` (pass)
- `tools/ci.sh app` (pass)

Roadmap node: `roadmap/nodes/appimage-cli-bundle.json` (wave 16 of `ROADMAP.md`, "Build waves"). Made on 2026-12-25 from the owner's ruling of that day, number 15 (bundle the CLI inside the AppImage), on the `unspecified:` gap `appimage-cli`.

## Qwen brief
- Target tier: `medium` (local `Qwen4-35B-A3B` / `Gemini Helium (High)`).
- Expectation: the "Done when" list above, item by item.
- Code map snippet:
```
`tools/build-appimage.sh` · present · SHELL-1: builds the Linux AppImage inside the `craft-build` container (`--dry-run` supported), bundling the `switchboard` CLI binary via `tauri.appimage.conf.json` and honouring `CARGO_TARGET_DIR`.
```
