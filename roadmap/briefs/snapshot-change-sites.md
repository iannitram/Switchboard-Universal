What: Three places load a snapshot, change `read_at` or `etag` on their copy and save the copy; a read in another process (the CLI's `refresh`, a headless pass, the window) that saved in between is overwritten by the older copy. They now go through `SnapshotStore::change` (node `state-file-locks`), so the fields are set on the snapshot that is in the file at that moment. (1) crates/core/src/github/poll.rs, `Poller::tick`, the arm `Ok((true, etag))` of the unchanged check: replace the clone, the two assignments and `self.store.save(&snap)` with `self.store.change(repo, |snap| { snap.read_at = now; snap.etag = etag.clone(); true })`. `Ok(_)` pushes the repo to `read` as today (also when the file went away in between); an `Err(e)` is kept with `first_error.get_or_insert(e)` as a failed save is today. (2) crates/cli/src/cli.rs, `refresh_one`: in the `(true, Some(_))` case replace the two assignments and `store.save(&snap)?` with `store.change(repo, |snap| { snap.read_at = now; snap.etag = etag.clone(); true })?` (`now` is `clock.now()` taken before the call) and still return `Ok("unchanged")`; after `refresh_all()?` replace the `if let Some(mut snap) = store.load(repo)? { ... store.save(&snap)?; }` block with `store.change(repo, |snap| { snap.etag = etag.clone(); true })?;`. A lock that cannot be taken in time is that repo's error, reported as a failed save is today. Write the test first in the new file crates/core/tests/gh_tick_change.rs (the fake transport of crates/core/tests/gh_etag_skip.rs is the model): a transport whose unchanged check, while it runs, saves a fresh snapshot of the same repo with one more issue through a second `SnapshotStore` over the same folder; after `tick` the stored snapshot still has that issue, with the tick's `read_at` and ETag. Update the `docs/code-map.md` line of each source file you change (find it by file name; line numbers move; a line stays under 400 bytes) and keep the code map tests green.

Where (change only these):
- `crates/core/src/github/poll.rs`
- `crates/cli/src/cli.rs`
- `crates/core/tests/gh_tick_change.rs`
- `docs/code-map.md`

Locked tests (must pass unedited, except where "What" names an edit):
- `crates/core/tests/gh_etag_skip.rs`
- `crates/core/tests/gh_poll_tick.rs`
- `crates/core/tests/gh_poll_paging.rs`

Size: Medium (Rust and, where a file under `app/` is listed, the face; any platform)

Done when:
1. In `gh_tick_change.rs`: a snapshot saved by another store while the unchanged check runs keeps its issues after the tick, and has the tick's `read_at` and ETag.
2. A tick over a repo whose answer is unchanged still lists the repo as read and leaves no lock file in the snapshot folder.
3. `refresh_one` no longer calls `store.save`: `grep -c 'store.save' crates/cli/src/cli.rs` is lower by two than before.
4. `gh_etag_skip.rs`, `gh_poll_tick.rs`, `gh_poll_paging.rs` and the CLI's `refresh` tests pass unedited.
5. Every `verify` command gives its expected result, and the `tools/ci.sh` part for what changed passes; the output is in the PR body.

Verify:
- `cargo test -p switchboard-core --test gh_tick_change` (fail-before)
- `tools/ci.sh rust` (pass)

Roadmap node: `roadmap/nodes/snapshot-change-sites.json` (wave 6 of `ROADMAP.md`, "Build waves"). Made on 2026-12-25 from the owner's ruling of that day, number 2: the callers of the locked snapshot store, on the `unspecified:` gap `state-file-locks and the cross-process half of write-refresh-window`.
