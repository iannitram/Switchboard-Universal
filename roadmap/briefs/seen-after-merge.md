What: WAIT-1, GH-3. `github::merge::merge` (crates/core/src/github/merge.rs) re-reads the repo after the push with `poller.after_write(job.repo)` and never calls `waiting::record_seen`, so after a merge from the CLI, MCP or the autopilot's merge pass that repo's items take the re-read's time until the window's next poll, and where the window never runs they keep moving. (1) crates/core/src/github/snapshot.rs: add to `SnapshotStore` `pub fn data_dir(&self) -> Option<&Path>`, the app data folder the store was made over (the parent of its `snapshot` folder). (2) merge.rs, in `merge`, right after `let _ = poller.after_write(job.repo);`: `if let Some(data) = poller.store.data_dir() { let _ = crate::waiting::record_seen(data); }`. The error is ignored: the merge has happened. Nothing is recorded when the merge is refused or `merge_pr.py` fails, since the function has returned by then. `live::after_write` already records and is not changed. Write the test first in the new file crates/core/tests/gh_merge_seen.rs: copy `STUB`, `setup`, `passing_pr` and the caller `pm` from crates/core/tests/gh_merge.rs (the stub `merge_pr.py` needs python3, as those tests do), and use a fake transport whose `graphql` answers one open issue labelled as needing me (the `answer` helper of crates/core/tests/waiting_since.rs has the shape). Update the `docs/code-map.md` line of each source file you change (find it by file name; line numbers move; a line stays under 400 bytes) and keep the code map tests green.

Where (change only these):
- `crates/core/src/github/merge.rs`
- `crates/core/src/github/snapshot.rs`
- `crates/core/tests/gh_merge_seen.rs`
- `docs/code-map.md`

Locked tests (must pass unedited):
- `crates/core/tests/gh_merge.rs`
- `crates/core/tests/auto_merge_pass.rs`
- `crates/core/tests/waiting_since.rs`

Size: Medium (Rust and, where a file under `app/` is listed, the face; any platform)

Done when:
1. `SnapshotStore::new(&data).data_dir()` is `Some` of `data`.
2. After a `merge` that pushed, with the clock at T1 and a `seen.json` that already holds the issue's item at T0, `seen.json` still holds it with `since` = T0 and `read::waiting::load` gives T0.
3. After a `merge` that pushed into a data folder with no `seen.json`, the file exists and holds the item with the re-read's time.
4. A refused merge (no PASS on the PR) and a push that fails leave `seen.json` as it was: absent stays absent.
5. `gh_merge.rs`, `gh_after_write.rs`, `auto_merge_pass.rs`, `gh_snapshot_store.rs` and `waiting_since.rs` pass unedited.
6. Every `verify` command gives its expected result, and the `tools/ci.sh` part for what changed passes; the output is in the PR body.

Verify:
- `cargo test -p switchboard-core --test gh_merge_seen` (fail-before)
- `tools/ci.sh rust` (pass)

Roadmap node: `roadmap/nodes/seen-after-merge.json` (wave 8 of `ROADMAP.md`, "Build waves"). Made on 2026-12-24 from the `unspecified:` gap `seen-cli-refresh`, after reading the code: no ruling of the owner's is needed to build it.
