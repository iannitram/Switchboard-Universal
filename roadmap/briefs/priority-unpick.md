What: GH-1, SKY-9. Every repo with a stored snapshot is read and shown, so taking a repo off the list I picked changes nothing until its snapshot file is removed by hand. My ruling of 2026-12-25: a repo off the list is no longer read and is left out of the Sky and Waiting on you; its stored snapshot stays on disk. My third set of rulings that day: the repo is dropped everywhere, the weekly backup included, and the save that takes it off says so in plain words; its stored data and its backups stay on disk. Every reader of the stored snapshots goes through `SnapshotStore::load_each` in crates/core/src/github/snapshot.rs: `load_all`; `github::live::repos` (the poll's `tick`, the Refresh button's `refresh_all`, and the CLI's `refresh`); `read::snapshots` (every read model: Sky, Constellation, Star, Waiting on you, Reports); `sky::model::load_with_ledger`; `waiting::load_at`, `record_seen` and `snapshot_age_minutes`; `guarded::snapshots_for`; `backup_run::repos` (Back up all and the weekly backup); and the autopilot's review, roadmap, merge and weekly passes. So the rule goes in that one function and in no caller. (1) crates/core/src/sky/priority.rs: add `pub fn watched(data_dir: &Path) -> Option<Vec<String>>`: `Some(order)` when `read(data_dir)` (node `priority-write`) gives a copy whose `picked` is true; `None` when there is no file, when the file does not read or parse, and when the copy is not picked (a copy made elsewhere keeps today's behaviour). (2) crates/core/src/github/snapshot.rs, `load_each`: after the loop has filled `snaps` and `unreadable` and before the two sorts, add `if let Some(order) = self.data_dir().and_then(crate::sky::priority::watched) { snaps.retain(|snap| order.contains(&snap.repo)); unreadable.retain(|bad| order.contains(&bad.repo)); }`. Nothing is deleted from disk. `load`, `save` and `path_for` do not change: one repo's snapshot still reads by name (the poll's ETag, the re-read after a write). The doc comments of `load_each` and `load_all` say that with a list I picked, a repo off the list is left out and its file stays. (3) crates/core/src/github/live.rs: `repos` does not change in code. It now answers exactly the picked list when there is one, because the stored repos it adds are already cut to the list. Reword its doc comment and the first sentence of the `//!` header to say so: with a list I picked, the repos to read are that list and nothing else; with a copy made elsewhere or none, the copy's order and then every stored repo. Then add two functions after `repos` (import `crate::clock::UnixSeconds`); they are the one way both faces save the list (nodes `priority-cli` and `priority-settings`), so the line is written once. `pub fn pick(data_dir: &Path, order: &[String], now: UnixSeconds) -> Result<Vec<String>, CoreError>`: `let before = repos(data_dir).unwrap_or_default();` (a list or a store that does not read names no repo), then `priority::write(data_dir, order, now)?;` (a refusal is returned as it is and nothing is written), then it answers the entries of `before` that are not in `order`, in `before`'s order: the repos this save took off, a repo that was read only because its snapshot is stored included. `pub fn taken_off_line(removed: &[String]) -> Option<String>`: `None` for an empty list; otherwise exactly `Taken off the list: <the repos joined by `, `>. A repo off the list is no longer read, shown or backed up weekly; its stored data and its backups stay on disk.` as one line with no line end. (4) SPEC.md, the GH-1 row only: in its first cell, right after `and keep it as the snapshot.`, insert `The repos are the ones I picked (SKY-9); one taken off the list is not read, is left out of every view and pass and is no longer backed up weekly, and its stored snapshot and its backups stay on disk.` The cell stays at most 800 characters; write no issue number. Write the tests first in the new file crates/core/tests/sky_priority_unpick.rs (crates/core/tests/gh_live.rs is the model for a temp data folder with stored snapshots; `SnapshotStore::new(data).save(&snap)` stores one). The file of a repo is `SnapshotStore::path_for(repo)`. A `priority.json` that does not parse is made by writing the text `{` to it, which fails the same way on Windows, Mac and Linux. If you add a `#[cfg(test)] mod` to a source file, it is the last item of that file. Update the `docs/code-map.md` line of each source file you change (find it by file name; line numbers move; a line stays under 400 bytes) and keep the code map tests green.

Where (change only these):
- `crates/core/src/sky/priority.rs`
- `crates/core/src/github/snapshot.rs`
- `crates/core/src/github/live.rs`
- `crates/core/tests/sky_priority_unpick.rs`
- `SPEC.md`
- `docs/code-map.md`

Locked tests (must pass unedited, except where "What" names an edit):
- `crates/core/tests/gh_live.rs`
- `crates/core/tests/gh_snapshot_store.rs`
- `crates/core/tests/gh_snapshot_store_review.rs`
- `crates/core/tests/gh_snapshot_unreadable.rs`
- `crates/core/tests/sky_model.rs`
- `crates/core/tests/read_sky.rs`
- `crates/core/tests/read_waiting.rs`
- `crates/core/tests/backup_run.rs`

Size: Medium (Rust and, where a file under `app/` is listed, the face; any platform)

Done when:
1. With snapshots stored for `a/one` and `b/two` and `priority::write(data, &["a/one"], now)`: `SnapshotStore::load_all` gives only `a/one`; `github::live::repos(data)` is `["a/one"]`; `backup_run::repos(data)` is `["a/one"]`.
2. In that state `sky::model::load(data, now)` has one constellation, `a/one`, and `waiting::load_at(data, now)` holds no item of `b/two` although its snapshot has an open issue labelled `needs-ian`.
3. `b/two`'s snapshot file is still on disk, byte for byte, and `SnapshotStore::load("b/two")` still reads it.
4. A file `b__two.json` that does not parse is not in `load_each`'s unreadable list while `b/two` is off the list, and is in it once `b/two` is on the list.
5. With a `priority.json` written by hand with no `picked` key, and with no `priority.json` at all, both repos are loaded, as before.
6. After `priority::write(data, &[], now)`, `load_all` and `live::repos` are empty; after a write naming both repos, both are back.
7. With snapshots stored for `a/one` and `b/two` and no `priority.json`, `github::live::pick(data, &["a/one"], now)` is `Ok(["b/two"])` and `priority.json` now holds `a/one` alone, picked; the same call again is `Ok([])`; `pick(data, &["b/two"], now)` is then `Ok(["a/one"])`.
8. `pick(data, &["a"], now)` is the core's refusal (`not owner/name`) and `priority.json` is byte for byte as it was. With the text `{` in `priority.json`, `pick(data, &["a/one"], now)` is `Ok([])` and the file parses afterwards.
9. `taken_off_line(&[])` is `None`; for `b/two` and `c/three` it is exactly `Taken off the list: b/two, c/three. A repo off the list is no longer read, shown or backed up weekly; its stored data and its backups stay on disk.`
10. SPEC.md's GH-1 row has the new sentence, with `no longer backed up weekly` in it, its first cell at most 800 characters; no other row changed.
11. `gh_live.rs`, `gh_snapshot_store.rs`, `gh_snapshot_store_review.rs`, `gh_snapshot_unreadable.rs`, `sky_model.rs`, `read_sky.rs`, `read_waiting.rs` and `backup_run.rs` pass unedited.
12. Every `verify` command gives its expected result, and the `tools/ci.sh` part for what changed passes; the output is in the PR body.

Verify:
- `cargo test -p switchboard-core --test sky_priority_unpick` (fail-before)
- `tools/ci.sh rust` (pass)
- `tools/ci.sh lint` (pass)

Roadmap node: `roadmap/nodes/priority-unpick.json` (wave 16 of `ROADMAP.md`, "Build waves"). Made on 2026-12-25 from the owner's ruling of that day, number 32 (taking a repo off the list stops Switchboard reading it and hides it; its stored snapshot stays on disk), on the `unspecified:` gap `priority-unpick`. Changed on 2026-12-25 by the owner's third set of rulings that day, ruling 34: the repo is dropped everywhere, the weekly backup included; `github::live::pick` saves the list and answers the repos taken off, and `taken_off_line` is the plain line both faces show; GH-1's new sentence names the weekly backup.

## Qwen brief
- Target tier: medium (`Gemini Neon (High)`).
- Expectation: the "Done when" list above, item by item (see `ROADMAP.md` "Surgical Wave & Unit Specifications" for full contracts and guardrails).
- Code map snippet:
```
`crates/core/src/sky/priority.rs` · present · SKY-9: `priority.json` (`PriorityCopy`, `parse`, `read`, `write`, `watched`, `check_order`), `age_days`, `age_line`, and `is_stale` (false when `picked`).
`crates/core/src/github/live.rs` · present · GH-1, GH-3, SKY-9: live poll (`repos`, `pick`, `taken_off_line`, `tick`, `refresh_all`, `after_write`), each read followed by `waiting::record_seen` (WAIT-3).
```
