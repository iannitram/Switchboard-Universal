What: SKY-9, GH-1. Switchboard decides which repos to read from `priority.json` in its data folder, and nothing in Switchboard writes that file, so a fresh install reads no repo. My rulings of 2026-12-25: I pick the repos in Settings (and with a matching command) and Switchboard writes the file itself; and a list I picked never goes stale. This node is the core half. In crates/core/src/sky/priority.rs: (1) How a picked list is told from an old copied one: the file Switchboard writes carries `"picked": true`. `PriorityCopy` gains `pub picked: bool` after `order` (doc: true when Switchboard wrote the list because I picked the repos; false for a copy made elsewhere). `parse` sets it to true only when the JSON's `picked` is the boolean `true`; a missing `picked`, or any other value, is false and is no error. (2) `is_stale` becomes `!copy.picked && now - copy.updated_at > STALE_DAYS * 86_400`, so `waiting::stale_priority_item` gives no item for a picked list and waiting.rs does not change. `age_days`, `age_line` and `STALE_DAYS` do not change: the sky still shows the list's age. (3) Add `pub fn check_order(order: &[String]) -> Result<(), CoreError>`: every entry is `owner/name` with exactly one `/`, both parts not empty and made only of ASCII letters, digits, `-`, `_` and `.`; otherwise `CoreError::Refused(format!("repos: `{entry}` is not owner/name"))`; an entry listed twice is `CoreError::Refused(format!("repos: `{entry}` is listed twice"))`. An empty list is allowed. `pub fn write(data_dir: &Path, order: &[String], now: UnixSeconds) -> Result<PriorityCopy, CoreError>`: `check_order` first (a refusal writes nothing), then the file `<data_dir>/priority.json` (`sky::model::PRIORITY_FILE`) is written whole through `crate::state_file::save` as `{"updated_at": "<now as YYYY-MM-DDTHH:MM:SSZ>", "order": [..], "picked": true}`; it answers `PriorityCopy { updated_at: now, order, picked: true }`. `pub fn read(data_dir: &Path) -> Result<Option<PriorityCopy>, CoreError>`: `None` when the file is missing, `parse`'s answer otherwise, a read error as `CoreError::Io("<path>: <e>")`. The time is formatted by a private `fn rfc3339(secs: UnixSeconds) -> String` in priority.rs, the same civil-date arithmetic as the private `rfc3339` of crates/core/src/backup.rs (read it; do not make that one public). The `//!` header says Switchboard writes the copy itself when I pick the repos (`write`), that such a copy is `picked` and never stale, and that a copy with no `picked` was made elsewhere and is stale after `STALE_DAYS`. (4) Three test files build a `PriorityCopy` field by field; each literal gets the one line `picked: false,` after its `order` field and nothing else changes in them: crates/core/tests/sky_priority.rs (two literals: in `copy_at` and in `parses_the_time_and_the_order_as_given`), crates/core/tests/waiting_local.rs (two: in `a_stale_priority_copy` and `a_fresh_priority_copy_gives_no_item`) and crates/core/tests/sky_model.rs (one: in `copy`). (5) SPEC.md, the SKY-9 row only: its first cell becomes `WHEN the sky draws, THE APP SHALL read the priority order from its priority copy (`priority.json` in the app data folder, which Switchboard writes itself when I pick the repos in Settings or with `switchboard repos set`; see [U4](#unknowns)) and show the copy's age. A list I picked never goes stale; a copy made elsewhere that is older than 7 days becomes a Waiting on you item.`; its "Done looks like" cell `The age is on the sky; a stale copy made elsewhere is not silently trusted.`; its check cell `Core test with an old copy made elsewhere and an old list I picked.` Write no issue number. Write the tests first in the new file crates/core/tests/sky_priority_write.rs. A repo taken off the list is the next node, `priority-unpick`. Update the `docs/code-map.md` line of each source file you change (find it by file name; line numbers move; a line stays under 400 bytes) and keep the code map tests green.

Where (change only these):
- `crates/core/src/sky/priority.rs`
- `crates/core/tests/sky_priority_write.rs`
- `crates/core/tests/sky_priority.rs`
- `crates/core/tests/waiting_local.rs`
- `crates/core/tests/sky_model.rs`
- `SPEC.md`
- `docs/code-map.md`

Locked tests (must pass unedited, except where "What" names an edit):
- `crates/core/tests/sky_priority.rs`
- `crates/core/tests/waiting_local.rs`
- `crates/core/tests/sky_model.rs`
- `crates/core/tests/waiting_priority.rs`
- `crates/core/tests/gh_live.rs`

Size: Medium (Rust and, where a file under `app/` is listed, the face; any platform)

Done when:
1. `write(data, &["a/one", "b/two"], 1_700_000_000)` leaves a `priority.json` that `parse` reads back with that order, `updated_at` 1_700_000_000 and `picked` true; the file's `updated_at` is `2023-11-14T22:13:20Z` and its `picked` is `true`.
2. After that write, `github::live::repos(data)` starts with `a/one`, `b/two`, in that order.
3. `read` of a data folder with no file is `Ok(None)`; after a write it is the copy written.
4. A list written by `write` is not stale 30 days later: `is_stale` is false and `waiting::priority_items(data, now + 30 * 86_400)` is empty. A file with the same date and order and no `picked` key gives the `Refresh the priority copy` item, as today.
5. `parse` of a copy with no `picked`, with `"picked": false` and with `"picked": "yes"` gives `picked: false`, and none of them is an error.
6. `a`, `a/b/c`, `/b`, `a/`, and `a/b c` are each refused as not owner/name, and `a/b` listed twice as listed twice; after a refusal the file is as it was (or still missing).
7. With a folder named `priority.json` in the way, `write` is `CoreError::Io` naming that path.
8. A second write replaces the first and leaves no temp file in the data folder.
9. SPEC.md's SKY-9 row reads as `what` gives it and no other row changed.
10. `sky_priority.rs`, `waiting_local.rs` and `sky_model.rs` differ only by the `picked: false,` lines (five in all); `waiting_priority.rs` and `gh_live.rs` pass unedited.
11. Every `verify` command gives its expected result, and the `tools/ci.sh` part for what changed passes; the output is in the PR body.

Verify:
- `cargo test -p switchboard-core --test sky_priority_write` (fail-before)
- `tools/ci.sh rust` (pass)
- `tools/ci.sh lint` (pass)

Roadmap node: `roadmap/nodes/priority-write.json` (wave 16 of `ROADMAP.md`, "Build waves"). Made on 2026-12-25 from the owner's ruling of that day, number 14 (Switchboard writes priority.json itself), on the `unspecified:` gap `priority-source`. Changed on 2026-12-25 by the owner's second set of rulings that day, ruling 32 (a list the owner picked never goes stale): the written file carries `picked: true`, `PriorityCopy` gains `picked`, and `is_stale` is false for it.

## Qwen brief
- Target tier: medium (`Gemini Neon (High)` / `Gemini Helium (High)`).
- Expectation: the "Done when" list above, item by item (see `ROADMAP.md` "Surgical Wave & Unit Specifications" for full contracts and guardrails).
- Code map snippet:
```
`crates/core/src/sky/priority.rs` · present · SKY-9: `priority.json` (`PriorityCopy`, `parse`, `read`, `write` setting `picked: true`, `check_order`), its age (`age_days`, `age_line`) and staleness (`is_stale`, never stale when `picked`).
```
