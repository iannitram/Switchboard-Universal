What: The pool edit ledger's `append_line` in crates/core/src/budget.rs opens the file and writes the line itself. Only that open and write move to `line_file::append` (node `line-file-stores`); everything else is the store's own and stays: the parent folders are still made first with `create_dir_all`, the length before the write is still taken for `LedgerUndo`, and a failed write still runs `LedgerUndo { log, len }.undo()` and returns `with_undo_failures(<the write's error>, stuck)`. So: replace the `OpenOptions` block and the `write_all` call with one call, `crate::line_file::append(log, &[row.to_string()])`; on `Err(e)` do the undo as today with `e` as the error (it is already `CoreError::Io("<log>: <e>")`, the same text the old `io` closure gave); on `Ok` return `LedgerUndo { log, len }`. Drop the `use std::io::Write;` line if nothing else in the function needs it. No signature changes. Write the test first in the new file crates/core/tests/budget_edit_lines.rs (crates/core/tests/budget_edit.rs is the model for a pool edit over a temp pipeline folder): it makes two pool edits and reads the edit ledger. Update the `docs/code-map.md` line of each source file you change (find it by file name; line numbers move; a line stays under 400 bytes) and keep the code map tests green.

Where (change only these):
- `crates/core/src/budget.rs`
- `crates/core/tests/budget_edit_lines.rs`
- `docs/code-map.md`

Locked tests (must pass unedited, except where "What" names an edit):
- `crates/core/tests/budget_edit.rs`
- `crates/core/tests/budget_edit_atomic.rs`
- `crates/core/tests/budget_edit_lock.rs`
- `crates/core/tests/budget_pool_edit.rs`

Size: Easy (Rust and, where a file under `app/` is listed, the face; any platform)

Done when:
1. After two pool edits the edit ledger holds two lines, each one JSON object ending in a newline.
2. An edit whose ledger path is blocked by a folder of the same name fails with an error naming that path, and `config.json` is as it was before the edit.
3. `grep -c 'line_file::append' crates/core/src/budget.rs` is 1, and `append_line` no longer names `OpenOptions`.
4. `budget_edit.rs`, `budget_edit_atomic.rs`, `budget_edit_lock.rs` and `budget_pool_edit.rs` pass unedited.
5. Every `verify` command gives its expected result, and the `tools/ci.sh` part for what changed passes; the output is in the PR body.

Verify:
- `grep -q 'line_file::append' crates/core/src/budget.rs` (fail-before)
- `cargo test -p switchboard-core --test budget_edit_lines` (pass)
- `tools/ci.sh rust` (pass)

Roadmap node: `roadmap/nodes/line-file-pool-edits.json` (wave 6 of `ROADMAP.md`, "Build waves"). Made on 2026-12-25 from the owner's ruling of that day, number 1: a follow-on store, on the `unspecified:` gap `line-file-stores`.

## Qwen brief
Expectation: the "Done when" list above, item by item.
Code map snippet:
```
`crates/core/src/budget.rs` · present · BUD-1 to BUD-4: pool rows from `fleet budget --json` (`read`, `refresh`, `RefreshTimer`), pool edits to `config.json` with a ledger row (`save_edit`, `save_pool_edit`, `edit_summary`), and Claude's pool as a reading plus a labelled estimate from local session logs (`with_claude`, `read_with_claude`, `refresh_with_claude`, `BudgetSnapshot`).
```
