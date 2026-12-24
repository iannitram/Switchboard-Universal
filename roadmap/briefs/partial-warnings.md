What: GH-1: a view names what a read left out. `read::snapshots` (crates/core/src/read/mod.rs) is where every read model (Sky, Constellation, Star, Waiting on you, Fleet errors) gets its snapshots and its warnings; it warns of a file that does not read and says nothing of a snapshot whose `partial` list (node `snapshot-partial`) is not empty. (1) read/mod.rs: add `pub const CAP_ENDING: &str = "the rest is not shown";` and, in `snapshots`, after the warnings for the files that do not read, one `Warning` for each word in each snapshot's `partial`, in the snapshots' order: `file` is the repo's `owner/name` and `reason` is `<repo>: the read stopped at <cap> <what>; the rest is not shown`, where `<cap>` is `github::poll::cap_of(word)` (a word with no cap is skipped) and `<what>` is `issues`, `labels`, `milestones`, or `pull requests` for `pulls`. Add `pub fn is_cap_warning(warning: &Warning) -> bool` (its `reason` ends with `CAP_ENDING`). (2) crates/cli/src/cli.rs, `left_out_lines`: a warning for which `read::is_cap_warning` is true prints `switchboard <command>: <reason>` with no ending; the others keep `; skipped, run switchboard refresh` or the ledger's ending (a refresh does not bring back what a cap cut). Add one case to the module `left_out_lines_tests` in cli.rs. The window's `WarningLine` shows the repo's name with the reason as its title, and MCP sends the warning in its `warnings` block; neither needs a change. Write the core test first in the new file crates/core/tests/read_partial.rs. Update the `docs/code-map.md` line of each source file you change (find it by file name; line numbers move; a line stays under 400 bytes) and keep the code map tests green.

Where (change only these):
- `crates/core/src/read/mod.rs`
- `crates/cli/src/cli.rs`
- `crates/core/tests/read_partial.rs`
- `docs/code-map.md`

Locked tests (must pass unedited):
- `crates/core/tests/read_waiting.rs`
- `crates/core/tests/read_sky.rs`
- `crates/cli/tests/mcp_warnings.rs`

Size: Easy (Rust and, where a file under `app/` is listed, the face; any platform)

Done when:
1. Over one stored snapshot of `o/a` with `partial: ["issues", "pulls"]`, `read::snapshots` gives two warnings, both with `file` `o/a`, whose reasons are `o/a: the read stopped at 1000 issues; the rest is not shown` and `o/a: the read stopped at 50 pull requests; the rest is not shown`.
2. With a snapshot file that does not read beside it, that file's warning comes first.
3. A snapshot with an empty `partial` gives no warning; `read::waiting::load` and `read::sky::load` over the partial snapshot carry the same two warnings.
4. `left_out_lines("sky", ..)` prints a cap warning as `switchboard sky: o/a: the read stopped at 1000 issues; the rest is not shown` and still ends a file's warning in `; skipped, run switchboard refresh`.
5. `read_waiting.rs`, `read_sky.rs`, `read_star.rs`, `read_constellation.rs`, `read_errors.rs`, `gh_snapshot_unreadable.rs` and the CLI's `mcp_warnings.rs` and `sky_github_cli.rs` pass unedited.
6. Every `verify` command gives its expected result, and the `tools/ci.sh` part for what changed passes; the output is in the PR body.

Verify:
- `cargo test -p switchboard-core --test read_partial` (fail-before)
- `tools/ci.sh rust` (pass)

Roadmap node: `roadmap/nodes/partial-warnings.json` (wave 9 of `ROADMAP.md`, "Build waves"). Made on 2026-12-24 from the `unspecified:` gap `partial-snapshot`, after reading the code: no ruling of the owner's is needed to build it.

## Qwen brief
Expectation: the "Done when" list above, item by item.
Code map snippet:
```
`crates/core/src/read/mod.rs` · present · The read models' root, one module per view: `Warning`, what an answer leaves out; `snapshots`, the stored snapshots with a warning for each file that does not read; `ledger_warning`, the one for a fleet ledger that does not.
`crates/cli/src/cli.rs` · present · CLI-1 to CLI-3: the commands `sky`, `star`, `waiting`, `reports`, `errors`, `budget`, `loadout`, `settings`, `queued`, `refresh`, `backup`, `archive`, `restore`, `confirm restore`, `drop`, `merge`, `set_pool_cap`, `pool_edit`, `spec validate` and `roadmap lint`; guarded writes go through `guarded` with `CliWrites` as the adapter.
```
