What: WAIT-1. A handoff's item leaves the list only when it is opened in the window. My ruling of 2026-12-25: one left unopened for 7 days expires. In crates/core/src/waiting.rs: (1) `pub const HANDOFF_EXPIRY_DAYS: i64 = 7;` and `pub fn handoff_expired(item: &Item, now: UnixSeconds) -> bool`: true when `item.source` is `Source::Handoff { .. }` and `now - item.since >= HANDOFF_EXPIRY_DAYS * 86_400`; false for every other source. (2) The reads leave expired handoffs out and write nothing: in `load_at`, and in `read::waiting::load` (crates/core/src/read/waiting.rs), the `local` list is filtered with `!handoff_expired(item, now)` right after it is loaded, before `nothing_read` is worked out and before `merge`. (3) The next handoff that is kept clears the expired ones for good: in `keep_handoff`, inside the `state_file::change` closure and before the item is added, load the local items, and for each one that `handoff_expired(item, now)` call `local.remove(&item.source)?` and remove its key from `prompts`; when any was removed the closure reports the prompts as changed. `open_handoff` is unchanged: an expired handoff whose prompt is still kept can still be opened by its id. (4) SPEC.md, the WAIT-1 row only: `Claude handoffs not yet opened` becomes `Claude handoffs not yet opened (one left unopened for 7 days leaves the list)`. Write no issue number; the cell stays at most 800 characters. Write the tests first in the new file crates/core/tests/waiting_handoff_expiry.rs (crates/core/tests/waiting_handoffs.rs is the model for a data folder and `add_handoff`). Update the `docs/code-map.md` line of each source file you change (find it by file name; line numbers move; a line stays under 400 bytes) and keep the code map tests green.

Where (change only these):
- `crates/core/src/waiting.rs`
- `crates/core/src/read/waiting.rs`
- `crates/core/tests/waiting_handoff_expiry.rs`
- `SPEC.md`
- `docs/code-map.md`

Locked tests (must pass unedited, except where "What" names an edit):
- `crates/core/tests/waiting_handoffs.rs`
- `crates/core/tests/waiting_local.rs`

Size: Medium (Rust and, where a file under `app/` is listed, the face; any platform)

Done when:
1. `handoff_expired` is false one second before 7 days and true at exactly 7 days; it is false for a `GuardedAction` item of any age.
2. A handoff added at `t` is in `load_at(data, t + 6 * 86_400)` and not in `load_at(data, t + 7 * 86_400)`; `read::waiting::load` agrees; neither read changes `waiting/local.json` or `waiting/handoffs.json`.
3. After a second handoff is added at `t + 8 * 86_400`, `waiting/local.json` holds only the second item and `waiting/handoffs.json` only the second prompt.
4. A guarded request 30 days old is still listed.
5. SPEC.md's WAIT-1 row names the 7 days and no other row changed.
6. `waiting_handoffs.rs`, `waiting_local.rs` and `read_waiting.rs` pass unedited.
7. Every `verify` command gives its expected result, and the `tools/ci.sh` part for what changed passes; the output is in the PR body.

Verify:
- `cargo test -p switchboard-core --test waiting_handoff_expiry` (fail-before)
- `tools/ci.sh rust` (pass)
- `tools/ci.sh lint` (pass)

Roadmap node: `roadmap/nodes/handoff-expiry.json` (wave 14 of `ROADMAP.md`, "Build waves"). Made on 2026-12-25 from the owner's ruling of that day, number 7 (unopened handoffs expire after 7 days), on the `unspecified:` gap `handoff-items`.
