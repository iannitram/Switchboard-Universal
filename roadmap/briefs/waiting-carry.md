What: WAIT-1, newest first. `waiting::carry` (crates/core/src/waiting.rs) has no caller, so every snapshot item's `since` is the snapshot's `read_at` and moves at each read. Keep the previous items' times in `<data>/waiting/seen.json`: add `pub fn record_seen(data_dir) -> Result<(), CoreError>` (under `FileLock`: `from_snapshots` of the snapshots that read, `carry` over the file's items, write with `lock::write_whole`) and `pub fn carry_seen(data_dir, items) -> Vec<Item>` (read only; a missing or unreadable file changes nothing). Call `record_seen` in `tick`, `refresh_all` and `after_write` in crates/core/src/github/live.rs, ignoring its error so a read still succeeds. Apply `carry_seen` to the snapshot items in `load_at` and in `waiting_items` (crates/cli/src/cli.rs, or `read/waiting.rs` if the read has moved there), so reading faces write nothing. Update the `docs/code-map.md` line of each source file you change (find it by file name; line numbers move) and keep the code map tests green.

Where (change only these):
- `crates/core/src/waiting.rs`
- `crates/core/src/github/live.rs`
- `crates/cli/src/cli.rs`
- `crates/core/tests/waiting_since.rs`
- `docs/code-map.md`

Locked tests (must pass unedited):
- `crates/core/tests/waiting_carry.rs`
- `crates/core/tests/gh_live.rs`

Size: Easy (Rust and, where a file under `app/` is listed, the face; any platform)

Done when:
1. After `live::tick` at T0 and again ten minutes later over the same labelled issue, the item from `load_at` still has `since` = T0.
2. A 304 answer (unchanged repo) does not move `since` either.
3. An item whose label is removed is gone at the next read; labelled again later it gets the new read's time.
4. With no `seen.json` the items are as today; `waiting` in the CLI shows the same order as the app.
5. `waiting_carry.rs`, `waiting_load.rs`, `waiting_snapshot.rs` and `gh_live.rs` pass unedited.
6. Every `verify` command gives its expected result, and the `tools/ci.sh` part for what changed passes; the output is in the PR body.

Verify:
- `cargo test -p switchboard-core --test waiting_since` (fail-before)
- `tools/ci.sh rust` (pass)

Roadmap node: `roadmap/nodes/waiting-carry.json` (wave 7 of `ROADMAP.md`, "Build waves"). Found by the 2026-12-23 Spec check: the Must's code is written and tested but no face calls it, or the two sides disagree.

## Qwen brief
Expectation: the "Done when" list above, item by item.
Code map snippet:
```
`crates/core/src/github/live.rs` · present · GH-1, GH-3: the app's poll over the snapshot store in the app data folder: `repos` (which repos to read), `tick`, `refresh_all` and `after_write`.
`crates/core/src/waiting.rs` · present · WAIT-1, WAIT-2, WAIT-3: Waiting on you (`Item`, `Source`, `merge`, `LocalItems`, `priority_items`); `tick_caldav`, `handoff_item` and `carry` have no caller yet, and only tests call `load` and `load_at`.
`crates/cli/src/cli.rs` · present · CLI-1 to CLI-3: the commands `sky`, `star`, `waiting`, `reports`, `errors`, `budget`, `loadout`, `settings`, `refresh`, `backup`, `archive`, `restore`, `confirm restore`, `drop`, `merge`, `set_pool_cap`, `pool_edit`, `spec validate` and `roadmap lint`; guarded writes go through `guarded` with `CliWrites` as the adapter.
```
