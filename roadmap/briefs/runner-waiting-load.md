What: A runner owner step is written to `<data>/waiting/runner-items.json` (crates/core/src/runner/waiting.rs, `RunnerItems`), but `waiting::load_at` never reads that file, so it never shows in Waiting on you. In crates/core/src/waiting.rs add `Source::RunnerStep { id: String }` and `pub fn runner_items(data_dir) -> Vec<Item>` over `RunnerItems::list()` (open items only): `what` = `<unit>: <needs>`, `why` = the item's `why` followed by ` Choices: <a, b>; recommended <a>.`, `link` = the file's path, action `Open the runner item`, `since` = `opened`. A file that does not read gives one item saying so, as the priority copy does. Merge these in `load_at` and in `waiting_items` (crates/cli/src/cli.rs, or `read/waiting.rs` if the read has moved there), where a runner item alone must not give the no-snapshot refusal. Answering stays outside this node. Update the `docs/code-map.md` line of each source file you change (find it by file name; line numbers move) and keep the code map tests green.

Where (change only these):
- `crates/core/src/waiting.rs`
- `crates/cli/src/cli.rs`
- `crates/core/tests/waiting_runner.rs`
- `docs/code-map.md`

Locked tests (must pass unedited):
- `crates/core/tests/runner_waiting.rs`
- `crates/core/tests/waiting_load.rs`

Size: Medium (Rust and, where a file under `app/` is listed, the face; any platform)
Blocked by: #567

Done when:
1. One open runner item appears in `load_at` with the fields above, newest first among the others; an answered item does not appear.
2. `switchboard waiting` lists it, also with no snapshot and no local items.
3. A corrupt `runner-items.json` gives one item naming the file, and the other items still show.
4. The code map line of crates/core/src/runner/waiting.rs no longer says these items are not in the Waiting on you view.
5. `runner_waiting.rs`, `waiting_load.rs` and `waiting_reports_cli.rs` pass unedited.
6. Every `verify` command gives its expected result, and the `tools/ci.sh` part for what changed passes; the output is in the PR body.

Verify:
- `cargo test -p switchboard-core --test waiting_runner` (fail-before)
- `tools/ci.sh rust` (pass)

Roadmap node: `roadmap/nodes/runner-waiting-load.json` (wave 7 of `ROADMAP.md`, "Build waves"). Found by the 2026-12-23 Spec check: the Must's code is written and tested but no face calls it, or the two sides disagree.
