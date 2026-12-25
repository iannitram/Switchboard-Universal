What: The bug ledger (`bugs.jsonl`) keeps its own code for reading lines and rewriting the file; `line_file` (node `line-file-stores`) now does both. In crates/core/src/bug/intake.rs: (1) `read_bugs(ledger)` gets its lines from `line_file::read(ledger)`: it skips each line that is empty after `trim()`, and parses the others with `serde_json::from_str`, a failure being `CoreError::Parse(format!("bugs.jsonl: {e}"))` exactly as today. A missing file is still no rows. (2) `edit_ledger` builds one `String` per bug with `serde_json::to_string` (the error stays `CoreError::Parse(e.to_string())`) and writes them with `line_file::rewrite(ledger, &lines)`. It still takes `FileLock::take(ledger, Duration::from_secs(10))` first and holds it until it returns. No public function changes its signature. (3) GLOSSARY.md: add, right after the `**State file**` entry and its `_Avoid_` line, the entry `**Line file**:` with the text `A file Switchboard owns that holds one JSON row per line; rows are appended, or the file is rewritten whole.` and the line `_Avoid_: log file, journal`. Write the test first in the new file crates/core/tests/bug_ledger_lines.rs: it writes a ledger by hand and calls `read_bugs`, `record` and `link_duplicate` (crates/core/tests/bug_intake.rs is the model for making a `Report`). Update the `docs/code-map.md` line of each source file you change (find it by file name; line numbers move; a line stays under 400 bytes) and keep the code map tests green.

Where (change only these):
- `crates/core/src/bug/intake.rs`
- `crates/core/tests/bug_ledger_lines.rs`
- `GLOSSARY.md`
- `docs/code-map.md`

Locked tests (must pass unedited, except where "What" names an edit):
- `crates/core/tests/bug_intake.rs`
- `crates/core/tests/bug_fix.rs`
- `crates/core/tests/bug_sweep.rs`

Size: Easy (Rust and, where a file under `app/` is listed, the face; any platform)

Done when:
1. A ledger with a blank line between two rows reads as two bugs.
2. A ledger whose second line is `{` gives `CoreError::Parse` whose text starts with `bugs.jsonl: `.
3. After `record` and then `link_duplicate`, the file holds one line per bug, each ending in a newline, and the folder holds no temp file and no lock file.
4. `grep -c 'line_file::' crates/core/src/bug/intake.rs` is at least 2 and the file no longer calls `std::fs::read_to_string` in `read_bugs`.
5. GLOSSARY.md has the `**Line file**` entry right after `**State file**`.
6. `bug_intake.rs`, `bug_fix.rs`, `bug_sweep.rs` and `bug_loop_live.rs` pass unedited.
7. Every `verify` command gives its expected result, and the `tools/ci.sh` part for what changed passes; the output is in the PR body.

Verify:
- `grep -q 'line_file::rewrite' crates/core/src/bug/intake.rs` (fail-before)
- `cargo test -p switchboard-core --test bug_ledger_lines` (pass)
- `tools/ci.sh rust` (pass)
- `tools/ci.sh lint` (pass)

Roadmap node: `roadmap/nodes/line-file-bugs.json` (wave 6 of `ROADMAP.md`, "Build waves"). Made on 2026-12-25 from the owner's ruling of that day, number 1, rule (c): the first follow-on store, on the `unspecified:` gap `line-file-stores`.

## Qwen brief
Expectation: the "Done when" list above, item by item.
Code map snippet:
```
`crates/core/src/bug/intake.rs` · present · the intake steps: `scan`, `capture`, `validate`, `owner`, `dedupe`, `link_duplicate`, `issue_text`, `record` and `archive`; private words are refused.
```
