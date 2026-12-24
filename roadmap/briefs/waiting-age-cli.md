What: GH-1: each view shows the snapshot's age; CLI-1: the CLI prints what the window shows. The core answer `read::waiting::WaitingAnswer` holds `age_minutes` (the oldest snapshot's age in whole minutes, `None` with no snapshot), and `fn waiting(json: bool)` in crates/cli/src/cli.rs keeps only the items. Keep the whole answer there and, when `age_minutes` is `Some(n)`, print one line to stderr before the items are printed: `switchboard waiting: snapshot <n> min old`. Build the line in a new `fn age_line(age: Option<i64>) -> Option<String>` beside `waiting_text`. Stdout does not change in either mode: the text lines and the `--json` array are pinned by crates/cli/tests/waiting_reports_cli.rs and read by scripts, which is why the age goes to stderr, where this command's warnings already go. `waiting_items` is shared with MCP and prints nothing new (MCP's age is the node `waiting-age-mcp`). This node comes after `seen-refresh-cli` only because both change cli.rs. Write the test first in the new file crates/cli/tests/waiting_age_cli.rs: copy the helpers `data_dir`, `save`, `switchboard`, `stdout` and `stderr` from waiting_reports_cli.rs. Update the `docs/code-map.md` line of each source file you change (find it by file name; line numbers move; a line stays under 400 bytes) and keep the code map tests green.

Where (change only these):
- `crates/cli/src/cli.rs`
- `crates/cli/tests/waiting_age_cli.rs`
- `docs/code-map.md`

Locked tests (must pass unedited):
- `crates/cli/tests/waiting_reports_cli.rs`
- `crates/cli/tests/mcp_warnings.rs`

Size: Easy (Rust and, where a file under `app/` is listed, the face; any platform)

Done when:
1. With one stored snapshot (`read_at: 2000`), `switchboard waiting` exits 0 and its stderr has exactly one line that starts `switchboard waiting: snapshot ` and ends ` min old`, with a whole number between them.
2. `switchboard waiting --json` prints the same stderr line, and its stdout still parses as a JSON array.
3. With no snapshot and one local item (added with `LocalItems::new(&data).add(..)`), the item is printed and stderr has no `min old` line.
4. `age_line(Some(12))` is `Some("switchboard waiting: snapshot 12 min old")` and `age_line(None)` is `None` (a unit test in cli.rs or through the binary).
5. Stdout of both modes is byte for byte what it was: `waiting_reports_cli.rs` and `mcp_warnings.rs` pass unedited.
6. Every `verify` command gives its expected result, and the `tools/ci.sh` part for what changed passes; the output is in the PR body.

Verify:
- `cargo test -p switchboard-cli --test waiting_age_cli` (fail-before)
- `tools/ci.sh rust` (pass)

Roadmap node: `roadmap/nodes/waiting-age-cli.json` (wave 8 of `ROADMAP.md`, "Build waves"). Made on 2026-12-24 from the `unspecified:` gap `seen-cli-refresh`, after reading the code: no ruling of the owner's is needed to build it.

## Qwen brief
Expectation: the "Done when" list above, item by item.
Code map snippet:
```
`crates/cli/src/cli.rs` · present · CLI-1 to CLI-3: the commands `sky`, `star`, `waiting`, `reports`, `errors`, `budget`, `loadout`, `settings`, `queued`, `refresh`, `backup`, `archive`, `restore`, `confirm restore`, `drop`, `merge`, `set_pool_cap`, `pool_edit`, `spec validate` and `roadmap lint`; guarded writes go through `guarded` with `CliWrites` as the adapter.
```
