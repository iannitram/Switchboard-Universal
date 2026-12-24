What: GH-3: any GitHub write re-reads that repo right after. Only the merge path does (crates/core/src/github/merge.rs); the archive and the restore over a live repo in crates/core/src/confirm.rs do not. Add `pub fn confirm_into_reading(data_dir, text, typed, into, caller, actions, after_write: &dyn Fn(&str) -> Result<(), CoreError>) -> Result<Done, CoreError>` holding the body of `confirm_into_with`, and make `confirm_into_with` call it with a no-op (its signature and `Actions` stay, the locked tests build them). Call `after_write(repo)` after an archive that answered `Archived::Now`, and after `actions.restore` over the live repo whether it succeeded or failed (it may have written before failing), then return the action's result; ignore `after_write`'s error. `confirm_into` calls `confirm_into_reading` with `github::live::after_write(&HttpTransport, data_dir, &SystemClock, repo)`, building the transport as the archive closure does. A restore into a new private repo writes nothing to the live repo and the new repo is not in the sky, so it re-reads nothing. Update the `docs/code-map.md` line of each source file you change (find it by file name; line numbers move) and keep the code map tests green.

Where (change only these):
- `crates/core/src/confirm.rs`
- `crates/core/tests/confirm_reread.rs`
- `docs/code-map.md`

Locked tests (must pass unedited):
- `crates/core/tests/confirm_guarded.rs`

Size: Medium (Rust and, where a file under `app/` is listed, the face; any platform)

Done when:
1. A confirmed archive with a fake `Actions` calls `after_write` exactly once, with the archived repo, after the archive.
2. A confirmed restore over the live repo calls it once with that repo, also when the restore answers an error; the error is still returned.
3. A refused confirm, `Archived::Already` and a restore into a new repo call it not at all.
4. An `after_write` that fails leaves `Done` and the cleared item as before.
5. `crates/core/tests/confirm_guarded.rs` passes unedited; both the app and the CLI reach the re-read through `confirm_into`.
6. Every `verify` command gives its expected result, and the `tools/ci.sh` part for what changed passes; the output is in the PR body.

Verify:
- `cargo test -p switchboard-core --test confirm_reread` (fail-before)
- `tools/ci.sh rust` (pass)

Roadmap node: `roadmap/nodes/write-refresh.json` (wave 7 of `ROADMAP.md`, "Build waves"). Found by the 2026-12-23 Spec check: the Must's code is written and tested but no face calls it, or the two sides disagree.
