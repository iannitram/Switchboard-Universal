What: GH-1, SKY-9. Every repo with a stored snapshot is read and shown, so taking a repo off the list I picked changes nothing until its snapshot file is removed by hand. My ruling of 2026-12-25: a repo off the list is no longer read and is left out of the Sky and Waiting on you; its stored snapshot stays on disk. Every reader of the stored snapshots goes through `SnapshotStore::load_each` in crates/core/src/github/snapshot.rs: `load_all`; `github::live::repos` (the poll's `tick`, the Refresh button's `refresh_all`, and the CLI's `refresh`); `read::snapshots` (every read model: Sky, Constellation, Star, Waiting on you, Reports); `sky::model::load_with_ledger`; `waiting::load_at`, `record_seen` and `snapshot_age_minutes`; `guarded::snapshots_for`; `backup_run::repos` (Back up all and the weekly backup); and the autopilot's review, roadmap, merge and weekly passes. So the rule goes in that one function and in no caller. (1) crates/core/src/sky/priority.rs: add `pub fn watched(data_dir: &Path) -> Option<Vec<String>>`: `Some(order)` when `read(data_dir)` (node `priority-write`) gives a copy whose `picked` is true; `None` when there is no file, when the file does not read or parse, and when the copy is not picked (a copy made elsewhere keeps today's behaviour). (2) crates/core/src/github/snapshot.rs, `load_each`: after the loop has filled `snaps` and `unreadable` and before the two sorts, add `if let Some(order) = self.data_dir().and_then(crate::sky::priority::watched) { snaps.retain(|snap| order.contains(&snap.repo)); unreadable.retain(|bad| order.contains(&bad.repo)); }`. Nothing is deleted from disk. `load`, `save` and `path_for` do not change: one repo's snapshot still reads by name (the poll's ETag, the re-read after a write). The doc comments of `load_each` and `load_all` say that with a list I picked, a repo off the list is left out and its file stays. (3) crates/core/src/github/live.rs: no code changes. `repos` now answers exactly the picked list when there is one, because the stored repos it adds are already cut to the list. Reword its doc comment and the first sentence of the `//!` header to say so: with a list I picked, the repos to read are that list and nothing else; with a copy made elsewhere or none, the copy's order and then every stored repo. (4) SPEC.md, the GH-1 row only: in its first cell, right after `and keep it as the snapshot.`, insert `The repos are the ones I picked (SKY-9); one taken off the list is not read and is left out of every view and pass, and its stored snapshot stays on disk.` The cell stays at most 800 characters; write no issue number. Write the tests first in the new file crates/core/tests/sky_priority_unpick.rs (crates/core/tests/gh_live.rs is the model for a temp data folder with stored snapshots; `SnapshotStore::new(data).save(&snap)` stores one). The file of a repo is `SnapshotStore::path_for(repo)`. Update the `docs/code-map.md` line of each source file you change (find it by file name; line numbers move; a line stays under 400 bytes) and keep the code map tests green.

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
7. SPEC.md's GH-1 row has the new sentence, its first cell at most 800 characters; no other row changed.
8. `gh_live.rs`, `gh_snapshot_store.rs`, `gh_snapshot_store_review.rs`, `gh_snapshot_unreadable.rs`, `sky_model.rs`, `read_sky.rs`, `read_waiting.rs` and `backup_run.rs` pass unedited.
9. Every `verify` command gives its expected result, and the `tools/ci.sh` part for what changed passes; the output is in the PR body.

Verify:
- `cargo test -p switchboard-core --test sky_priority_unpick` (fail-before)
- `tools/ci.sh rust` (pass)
- `tools/ci.sh lint` (pass)

Roadmap node: `roadmap/nodes/priority-unpick.json` (wave 16 of `ROADMAP.md`, "Build waves"). Made on 2026-12-25 from the owner's ruling of that day, number 32 (taking a repo off the list stops Switchboard reading it and hides it; its stored snapshot stays on disk), on the `unspecified:` gap `priority-unpick`.
