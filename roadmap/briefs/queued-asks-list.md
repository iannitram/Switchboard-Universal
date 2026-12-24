What: FD-3: a queued ask waits for me to send it, but `frontdoor::answer::queued_asks` has no caller, so no face lists the held asks. Add the CLI command `switchboard queued`: a `queued` arm in the command match of crates/cli/src/cli.rs (also in the list that takes `no_more_words`) that calls `queued_asks` on the data folder and prints one line per ask, `<handoff id> | <kind, or -> | <text>` through `terminal_safe`, or `No asks are held.`; with `--json` a list of `{"handoff_id", "kind", "text"}`. Add `queued | ` to `USAGE` after the `rate ...` entry and a row `queued` to `REGISTRY` in crates/core/src/faces.rs (`READ`, no tauri, cli `queued`, no mcp, `ALL_ROLES`). It only lists; nothing is sent. Update the `docs/code-map.md` line of each source file you change (find it by file name; line numbers move) and keep the code map tests green.

Where (change only these):
- `crates/cli/src/cli.rs`
- `crates/core/src/faces.rs`
- `crates/cli/tests/queued_cli.rs`
- `docs/code-map.md`

Locked tests (must pass unedited):
- `crates/core/tests/faces_registry.rs`
- `crates/core/tests/fd_queued_ask.rs`

Size: Easy (Rust and, where a file under `app/` is listed, the face; any platform)

Done when:
1. With a thread whose last turn is a queued user turn, `switchboard queued` prints its id, kind and text; `--json` gives the same as a list of one object.
2. A thread whose queued ask has since been answered is not listed; with none held the output is `No asks are held.` and exit 0.
3. `switchboard queued extra` is a usage error.
4. `faces_registry.rs`, `face_parity.rs`, `fd_queued_ask.rs` and the other CLI tests pass unedited; `tools/ci.sh lint` passes (the MCP tool list is unchanged).
5. Every `verify` command gives its expected result, and the `tools/ci.sh` part for what changed passes; the output is in the PR body.

Verify:
- `cargo test -p switchboard-cli --test queued_cli` (fail-before)
- `tools/ci.sh rust` (pass)
- `tools/ci.sh lint` (pass)

Roadmap node: `roadmap/nodes/queued-asks-list.json` (wave 7 of `ROADMAP.md`, "Build waves"). Found by the 2026-12-23 Spec check: the Must's code is written and tested but no face calls it, or the two sides disagree.

## Qwen brief
Expectation: the "Done when" list above, item by item.
Code map snippet:
```
`crates/core/src/faces.rs` · present · The command registry `REGISTRY`: each `CommandSpec` gives a command's `Effect`s and its Tauri, CLI, MCP or `ui_only` faces, with MCP roles, input schema and description.
`crates/cli/src/cli.rs` · present · CLI-1 to CLI-3: the commands `sky`, `star`, `waiting`, `reports`, `errors`, `budget`, `loadout`, `settings`, `refresh`, `backup`, `archive`, `restore`, `confirm restore`, `drop`, `merge`, `set_pool_cap`, `pool_edit`, `spec validate` and `roadmap lint`; guarded writes go through `guarded` with `CliWrites` as the adapter.
```
