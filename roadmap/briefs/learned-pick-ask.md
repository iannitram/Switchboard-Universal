What: `route_with_rows` (node `learned-pick`) picks by FD-4 when it is given rows; nothing gives it any. In crates/core/src/frontdoor/ask.rs, `ask_on` loads the rows once per ask, before it routes, for a real ask and a dry run alike: (1) the ledger rows: `joblog::read_all` over the events `joblog::read_ledger` reads from `joblog::ledger_files(fleet.root(), <state dir>)`, where the state dir is found as `reports::state_dir` finds it, with `FLEET_STATE_DIR` taken through `seams.env`; a ledger that cannot be read gives no ledger rows and the ask goes on (no error, no line). (2) every row of `reports::thread_rows(data_dir)`. The `router` closure in `ask_on` then calls `router::route_with_rows(message, index, gate, complexity, seams.small, &rows)`. `ask::Seams` is unchanged; `chat::route_message` and `chat::route_in_thread` are left as they are. Read `reports.rs` and `joblog.rs` for the exact names before you write; use the functions that exist, add none to them. Add one test to crates/core/tests/fd_learned_route.rs (the file `learned-pick` made), through `ask::ask_on` with `dry_run` true: a data folder whose threads hold 6 rated passing rows for a cheaper model of a kind gives a reply whose route is that model (crates/core/tests/fd_ask.rs, or the test file that calls `ask_on` today, is the model for the fleet stub and `Seams`). SPEC.md, the FD-4 row only: remove the sentence `Planned: the rule is written and tested, and routing does not use it yet.` from its "Done looks like" cell; the Must's own words do not change. The code map line of `crates/core/src/frontdoor/ask.rs` says an ask loads the ledger's and the threads' rows and routes with them (FD-4). Re-date the map's first `Updated:` line. Update the `docs/code-map.md` line of each source file you change (find it by file name; line numbers move; a line stays under 400 bytes) and keep the code map tests green.

Where (change only these):
- `crates/core/src/frontdoor/ask.rs`
- `crates/core/tests/fd_learned_route.rs`
- `SPEC.md`
- `docs/code-map.md`

Locked tests (must pass unedited, except where "What" names an edit):
- `crates/core/tests/fd_learned_pick.rs`
- `crates/core/tests/fd_route.rs`

Size: Medium (Rust and, where a file under `app/` is listed, the face; any platform)

Done when:
1. `ask_on` with `dry_run` true over a data folder whose threads hold 6 rated passing rows for a cheaper model routes to that model; with 5 such rows it routes as before.
2. An ask over a pipeline folder with no ledger file routes as before and returns no error.
3. SPEC.md's FD-4 row has no `Planned:` sentence, and no other row changed.
4. The code map line of `ask.rs` names the rows and FD-4.
5. No existing test file changes other than the one test added to `fd_learned_route.rs`.
6. Every `verify` command gives its expected result, and the `tools/ci.sh` part for what changed passes; the output is in the PR body.

Verify:
- `grep -q 'route_with_rows' crates/core/src/frontdoor/ask.rs` (fail-before)
- `cargo test -p switchboard-core --test fd_learned_route` (pass)
- `tools/ci.sh rust` (pass)
- `tools/ci.sh lint` (pass)

Roadmap node: `roadmap/nodes/learned-pick-ask.json` (wave 6 of `ROADMAP.md`, "Build waves"). Made on 2026-12-25 from the owner's ruling of that day, number 3: the front door half, on the `unspecified:` gap `learned-pick`.
