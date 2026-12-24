What: WAIT-1, newest first; CLI-2, `refresh` does what the Refresh button does. The window's poll, its Refresh and its re-read after a write call `waiting::record_seen` (crates/core/src/github/live.rs), so an item keeps the time it was first seen. `refresh_with` in crates/cli/src/cli.rs reads the repos itself (`refresh_one`) and never records, so where only the CLI runs every item's `since` moves at each read. In `refresh_with`, after the loop over the repos and before the JSON rows are printed, add `let _ = switchboard_core::waiting::record_seen(data);` (use the file's existing `waiting` import if it has one). The error is ignored, as in live.rs: the refresh still succeeds and the next one records again. Call it whether or not a repo failed. Change nothing else: `refresh_one`, the printed rows and the exit code stay. Write the test first in the new file crates/cli/tests/refresh_seen_cli.rs: copy the head of crates/cli/tests/refresh_backup_cli.rs (the two `#[path]` modules, since the crate has no library target) and its fake GitHub transport, and drive `cli::refresh_with` with a `FixedClock`. The GraphQL answer for one open issue labelled as needing me is the `answer` helper of crates/core/tests/waiting_since.rs. Update the `docs/code-map.md` line of each source file you change (find it by file name; line numbers move; a line stays under 400 bytes) and keep the code map tests green.

Where (change only these):
- `crates/cli/src/cli.rs`
- `crates/cli/tests/refresh_seen_cli.rs`
- `docs/code-map.md`

Locked tests (must pass unedited):
- `crates/cli/tests/refresh_backup_cli.rs`
- `crates/core/tests/waiting_since.rs`

Size: Easy (Rust and, where a file under `app/` is listed, the face; any platform)

Done when:
1. After `refresh_with` at T0 over a repo with one open issue labelled as needing me, `<data>/waiting/seen.json` exists and holds that item with `since` = T0.
2. After a second `refresh_with` ten minutes later over the same issue, `read::waiting::load` gives that item with `since` = T0, not the second read's time.
3. A `refresh_with` in which one of two repos fails still records the item of the repo that read, and still exits 1.
4. When `seen.json` cannot be written (`<data>/waiting` is a file), `refresh_with` prints and exits as it did before.
5. `refresh_backup_cli.rs` and `crates/core/tests/waiting_since.rs` pass unedited.
6. Every `verify` command gives its expected result, and the `tools/ci.sh` part for what changed passes; the output is in the PR body.

Verify:
- `cargo test -p switchboard-cli --test refresh_seen_cli` (fail-before)
- `tools/ci.sh rust` (pass)

Roadmap node: `roadmap/nodes/seen-refresh-cli.json` (wave 8 of `ROADMAP.md`, "Build waves"). Made on 2026-12-24 from the `unspecified:` gap `seen-cli-refresh`, after reading the code: no ruling of the owner's is needed to build it.

## Qwen brief
Expectation: the "Done when" list above, item by item.
Code map snippet:
```
`crates/cli/src/cli.rs` · present · CLI-1 to CLI-3: the commands `sky`, `star`, `waiting`, `reports`, `errors`, `budget`, `loadout`, `settings`, `queued`, `refresh`, `backup`, `archive`, `restore`, `confirm restore`, `drop`, `merge`, `set_pool_cap`, `pool_edit`, `spec validate` and `roadmap lint`; guarded writes go through `guarded` with `CliWrites` as the adapter.
```
