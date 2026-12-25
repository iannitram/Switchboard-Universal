What: CLI-1. The command that matches the Settings picker of `priority-settings`. In crates/cli/src/cli.rs: (1) `USAGE` gains `repos [set <owner/name>...] | ` right after `queued | `. (2) The command match gains `Some("repos") => repos_command(&args, cwd, err)` and a new `fn repos_command`. With no more words: it reads `sky::priority::read(&data)` (the data folder from `data_or_fail()`) and prints one repo per line in order, or `No repos are picked.` when there is no file or the list is empty; with `--json` it prints `{"order": [..], "updated_at": <the copy's unix seconds, or null>}` through `print_json("repos", ..)`. With `set` and one or more repos: in a job worktree (`switchboard_core::rules::is_job_worktree(cwd)`) it is refused with `switchboard repos: refused in a job worktree` and exit 1 and nothing is written; otherwise `sky::priority::write(&data, &repos, SystemClock.now())`, then `Watching <n> repo(s).` (with `--json` the same object as the list). `repos set` with no repo, and any other word after `repos`, is a usage error through `usage_failure` (`repos takes nothing, or set <owner/name>...`). A core error is `switchboard repos: <error>` on stderr through `fail_core` and `exit_with`, as `queued_command` does it. (3) crates/core/src/faces.rs, `REGISTRY`: two rows after the `queued` row, `row!("repos", READ, None, Some("repos"), None, None, ALL_ROLES, None, None)` and `row!("repos_set", LOCAL, None, Some("repos"), None, None, ALL_ROLES, None, None)`. (4) crates/core/tests/faces_registry.rs pins the number of CLI words: in `the_parsers_read_the_real_lists` change `assert_eq!(words.len(), 25, ...)` to 26. That is the only edit to that file. (5) `refresh_with` in the same file: its message for no repos, `switchboard: refresh: no repos (no snapshot and no priority copy)`, becomes `switchboard: refresh: no repos to read (none is picked and no snapshot is stored)`; since node `priority-unpick` an empty list I picked reads nothing even when snapshots are stored, and the old words would be untrue. No test pins the old text. Write the tests first in the new file crates/cli/tests/repos_cli.rs (crates/cli/tests/queued_cli.rs is the model for running the binary over a temp data folder). Update the `docs/code-map.md` line of each source file you change (find it by file name; line numbers move; a line stays under 400 bytes) and keep the code map tests green.

Where (change only these):
- `crates/cli/src/cli.rs`
- `crates/core/src/faces.rs`
- `crates/cli/tests/repos_cli.rs`
- `crates/core/tests/faces_registry.rs`
- `docs/code-map.md`

Locked tests (must pass unedited, except where "What" names an edit):
- `crates/core/tests/faces_registry.rs`
- `crates/core/tests/face_parity.rs`
- `crates/cli/tests/face_parity_mcp.rs`
- `crates/cli/tests/queued_cli.rs`

Size: Medium (Rust and, where a file under `app/` is listed, the face; any platform)

Done when:
1. With no `priority.json`, `switchboard repos` prints `No repos are picked.` and exits 0; `--json` gives `{"order": [], "updated_at": null}`.
2. `switchboard repos set a/one b/two` prints `Watching 2 repo(s).`, and `switchboard repos` then prints `a/one` and `b/two` on two lines.
3. `switchboard repos set a/one a/one` exits 1 with `switchboard repos: ` and `listed twice` on stderr, and the file is as it was.
4. `switchboard repos set` and `switchboard repos list` are usage errors (exit 2).
5. Run in a job worktree, `repos set a/one` exits 1 with `refused in a job worktree` and writes nothing; `repos` alone still lists.
6. `faces_registry.rs` passes with the count at 26 and no other edit; `face_parity.rs`, `face_parity_mcp.rs` and `mcp_registry.rs` pass unedited; `tools/ci.sh lint` passes (the MCP tool list is unchanged).
7. `grep -c 'no snapshot and no priority copy' crates/cli/src/cli.rs` is 0 and `grep -c 'none is picked and no snapshot is stored' crates/cli/src/cli.rs` is 1.
8. Every `verify` command gives its expected result, and the `tools/ci.sh` part for what changed passes; the output is in the PR body.

Verify:
- `cargo test -p switchboard-cli --test repos_cli` (fail-before)
- `tools/ci.sh rust` (pass)
- `tools/ci.sh lint` (pass)

Roadmap node: `roadmap/nodes/priority-cli.json` (wave 16 of `ROADMAP.md`, "Build waves"). Made on 2026-12-25 from the owner's ruling of that day, number 14 (and a matching command), on the `unspecified:` gap `priority-source`. Changed on 2026-12-25 by the owner's second set of rulings that day, ruling 32: `refresh`'s message for no repos is reworded, since an empty picked list now reads nothing.
