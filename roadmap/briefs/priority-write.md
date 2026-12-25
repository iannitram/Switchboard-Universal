What: SKY-9, GH-1. Switchboard decides which repos to read from `priority.json` in its data folder, and nothing in Switchboard writes that file, so a fresh install reads no repo. My ruling of 2026-12-25: I pick the repos in Settings (and with a matching command) and Switchboard writes the file itself. This node is the core half. In crates/core/src/sky/priority.rs add: `pub fn check_order(order: &[String]) -> Result<(), CoreError>`: every entry is `owner/name` with exactly one `/`, both parts not empty and made only of ASCII letters, digits, `-`, `_` and `.`; otherwise `CoreError::Refused(format!("repos: `{entry}` is not owner/name"))`; an entry listed twice is `CoreError::Refused(format!("repos: `{entry}` is listed twice"))`. An empty list is allowed. `pub fn write(data_dir: &Path, order: &[String], now: UnixSeconds) -> Result<PriorityCopy, CoreError>`: `check_order` first (a refusal writes nothing), then the file `<data_dir>/priority.json` (`sky::model::PRIORITY_FILE`) is written whole through `crate::state_file::save` as `{"updated_at": "<now as YYYY-MM-DDTHH:MM:SSZ>", "order": [..]}`, the shape `parse` reads; it answers `PriorityCopy { updated_at: now, order }`. `pub fn read(data_dir: &Path) -> Result<Option<PriorityCopy>, CoreError>`: `None` when the file is missing, `parse`'s answer otherwise, a read error as `CoreError::Io("<path>: <e>")`. The time is formatted by a private `fn rfc3339(secs: UnixSeconds) -> String` in priority.rs, the same civil-date arithmetic as the private `rfc3339` of crates/core/src/backup.rs (read it; do not make that one public). `parse`, `age_days`, `is_stale` and `STALE_DAYS` do not change, and the 7-day rule still applies to a list I picked (whether it should is an open question in `unspecified:`). SPEC.md, the SKY-9 row only: its first cell becomes `WHEN the sky draws, THE APP SHALL read the priority order from its priority copy (`priority.json` in the app data folder, which Switchboard writes itself when I pick the repos in Settings or with `switchboard repos set`; see [U4](#unknowns)) and show the copy's age; older than 7 days it becomes a Waiting on you item.` Write no issue number. Write the tests first in the new file crates/core/tests/sky_priority_write.rs. Update the `docs/code-map.md` line of each source file you change (find it by file name; line numbers move; a line stays under 400 bytes) and keep the code map tests green.

Where (change only these):
- `crates/core/src/sky/priority.rs`
- `crates/core/tests/sky_priority_write.rs`
- `SPEC.md`
- `docs/code-map.md`

Locked tests (must pass unedited, except where "What" names an edit):
- `crates/core/tests/sky_priority.rs`
- `crates/core/tests/waiting_priority.rs`
- `crates/core/tests/gh_live.rs`

Size: Medium (Rust and, where a file under `app/` is listed, the face; any platform)

Done when:
1. `write(data, &["a/one", "b/two"], 1_700_000_000)` leaves a `priority.json` that `parse` reads back with that order and `updated_at` 1_700_000_000; the file's `updated_at` is `2023-11-14T22:13:20Z`.
2. After that write, `github::live::repos(data)` starts with `a/one`, `b/two`, in that order.
3. `read` of a data folder with no file is `Ok(None)`; after a write it is the copy written.
4. `a`, `a/b/c`, `/b`, `a/`, and `a/b c` are each refused as not owner/name, and `a/b` listed twice as listed twice; after a refusal the file is as it was (or still missing).
5. With a folder named `priority.json` in the way, `write` is `CoreError::Io` naming that path.
6. A second write replaces the first and leaves no temp file in the data folder.
7. SPEC.md's SKY-9 row reads as `what` gives it; `sky_priority.rs`, `waiting_priority.rs`, `gh_live.rs` and `sky_model.rs` pass unedited.
8. Every `verify` command gives its expected result, and the `tools/ci.sh` part for what changed passes; the output is in the PR body.

Verify:
- `cargo test -p switchboard-core --test sky_priority_write` (fail-before)
- `tools/ci.sh rust` (pass)
- `tools/ci.sh lint` (pass)

Roadmap node: `roadmap/nodes/priority-write.json` (wave 16 of `ROADMAP.md`, "Build waves"). Made on 2026-12-25 from the owner's ruling of that day, number 14 (Switchboard writes priority.json itself), on the `unspecified:` gap `priority-source`.
