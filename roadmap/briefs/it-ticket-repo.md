What: WAIT-1: each item is linked to its source. `Source::ItTicket { number }` (crates/core/src/waiting.rs) holds the issue number without the repo, unlike `NeedsMe`, `ReviewFail` and `LadderAtFable`. (1) Make it `ItTicket { #[serde(default)] repo: String, number: u64 }` (the doc comment says `repo` is `owner/name`, empty only in a file written before the field), and in `from_snapshots` build it with `repo: repo.clone()`. (2) State files. `<data>/waiting/seen.json` holds items with their source, and one written before this change has `{"ItTicket":{"number":8}}`; with `serde(default)` it still loads, with an empty repo. So that such an item keeps its first-seen time, `carry` matches an old item to a new one when their links are equal and either their sources are equal or both are `ItTicket` with the same number and the old one's repo is empty (add a private `fn same_source(old: &Source, new: &Source) -> bool`). The next `record_seen` then writes the item back with its repo. `<data>/waiting/local.json` never holds an IT ticket item (they come from the snapshot only); one found there loads the same way and is left as it is. No file is rewritten just to add the field. (3) Two locked tests build the old shape and stop compiling; change only these constructions: in crates/core/tests/waiting_local.rs, `item("7", 7, Source::ItTicket { number: 8 })` becomes `item("7", 7, Source::ItTicket { repo: "o/r".into(), number: 8 })`; in crates/core/tests/waiting_handoffs.rs, `&Source::ItTicket { number: 1 }` becomes `&Source::ItTicket { repo: "owner/pipeline".to_string(), number: 1 }`. Nothing else builds or matches the variant (`it::ItTicket` in it.rs is another type). The JSON a face gets for such an item's `source` gains the `repo` key; no test pins that object and no face reads it. Write the new test first in crates/core/tests/waiting_it_repo.rs. Update the `docs/code-map.md` line of each source file you change (find it by file name; line numbers move; a line stays under 400 bytes) and keep the code map tests green.

Where (change only these):
- `crates/core/src/waiting.rs`
- `crates/core/tests/waiting_local.rs`
- `crates/core/tests/waiting_handoffs.rs`
- `crates/core/tests/waiting_it_repo.rs`
- `docs/code-map.md`

Locked tests (must pass unedited):
- `crates/core/tests/waiting_carry.rs`
- `crates/core/tests/waiting_since.rs`

Size: Easy (Rust and, where a file under `app/` is listed, the face; any platform)

Done when:
1. `from_snapshots` over a snapshot of `owner/pipeline` with an open issue 1 labelled `it` and as needing me gives the source `ItTicket { repo: "owner/pipeline", number: 1 }`.
2. The JSON `{"ItTicket":{"number":8}}` deserializes to `ItTicket { repo: "", number: 8 }`, and `ItTicket { repo: "o/r", number: 8 }` serializes with both keys.
3. With a `seen.json` written in the old shape for that ticket at T0 (the same link), `carry_seen` gives the new item `since` = T0, and after `record_seen` the file holds the item with its repo and `since` = T0.
4. Two tickets with the same number in two repos keep two times: their links differ.
5. `waiting_carry.rs`, `waiting_since.rs`, `waiting_snapshot.rs`, `waiting_load.rs` and `read_waiting.rs` pass unedited; `waiting_local.rs` and `waiting_handoffs.rs` pass with only the one construction changed in each.
6. Every `verify` command gives its expected result, and the `tools/ci.sh` part for what changed passes; the output is in the PR body.

Verify:
- `cargo test -p switchboard-core --test waiting_it_repo` (fail-before)
- `tools/ci.sh rust` (pass)

Roadmap node: `roadmap/nodes/it-ticket-repo.json` (wave 11 of `ROADMAP.md`, "Build waves"). Made on 2026-12-24 from the `unspecified:` gap `it-ticket-repo`, after reading the code: no ruling of the owner's is needed to build it.

## Qwen brief
Expectation: the "Done when" list above, item by item.
Code map snippet:
```
`crates/core/src/waiting.rs` · present · WAIT-1 to WAIT-3: Waiting on you (`Item`, `Source`, `merge`, `LocalItems`, IT tickets, `priority_items`, `runner_items`); first-shown times (`record_seen`, `carry_seen`); snapshot age (`oldest_age_minutes`); Claude handoffs (`add_handoff`, `add_chat_handoff`, `open_handoff`); `tick_caldav` has no caller, only tests call `load`, `load_at`.
```
