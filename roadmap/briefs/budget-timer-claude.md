What: BUD-4. The 30-minute refresh thread in app/src-tauri/src/main.rs emits the bare rows of `RefreshTimer::tick` as the `budget-rows` event, and `unwrapBudget` in app/src/views/Budget.tsx turns a bare list into `claude: null`, so an open Budget view loses Claude's reading and estimate at each push. Add `pub fn with_claude(rows: Vec<PoolRow>, now: UnixSeconds, projects_dirs: &[PathBuf]) -> Result<BudgetSnapshot, CoreError>` to crates/core/src/budget.rs, using `claude_for_rows`; make `refresh_with_claude` and `read_with_claude` use it. In main.rs, after `Some(Ok(rows))`, call it with `SystemClock.now()` and `budget::claude_projects_dirs_env()` and emit the `BudgetSnapshot`; if it errors, record it as the other errors in that loop are recorded and emit `BudgetSnapshot { rows, claude: None }`. `RefreshTimer::tick` and the face stay as they are. Update the `docs/code-map.md` line of each source file you change (find it by file name; line numbers move) and keep the code map tests green.

Where (change only these):
- `crates/core/src/budget.rs`
- `app/src-tauri/src/main.rs`
- `crates/core/tests/budget_push.rs`
- `docs/code-map.md`

Locked tests (must pass unedited):
- `crates/core/tests/budget_refresh.rs`
- `crates/core/tests/budget_claude.rs`

Size: Easy (Rust and, where a file under `app/` is listed, the face; any platform)

Done when:
1. `with_claude` over rows with a `claude` pool and a fixture session-log folder returns those rows and `claude: Some(..)` with the reading percentage and the estimate counted since the reading.
2. `with_claude` over rows with no `claude` pool returns `claude: None`.
3. The timer thread in main.rs emits a `BudgetSnapshot` (object with `rows` and `claude`) on `budget-rows`, never a bare list.
4. `budget_refresh.rs`, `budget_claude.rs`, `Budget.test.tsx` and `BudgetClaude.test.tsx` pass unedited.
5. Every `verify` command gives its expected result, and the `tools/ci.sh` part for what changed passes; the output is in the PR body.

Verify:
- `cargo test -p switchboard-core --test budget_push` (fail-before)
- `tools/ci.sh rust` (pass)
- `tools/ci.sh app` (pass)

Roadmap node: `roadmap/nodes/budget-timer-claude.json` (wave 7 of `ROADMAP.md`, "Build waves"). Found by the 2026-12-23 Spec check: the Must's code is written and tested but no face calls it, or the two sides disagree.

## Qwen brief
Expectation: the "Done when" list above, item by item.
Code map snippet:
```
`crates/core/src/budget.rs` · present · BUD-1 to BUD-4: pool rows from `fleet budget --json` (`read`, `refresh`, `RefreshTimer`), pool edits to `config.json` with a ledger row (`save_edit`, `save_pool_edit`, `edit_summary`), and Claude's pool as a reading plus a labelled estimate from local session logs (`read_with_claude`, `refresh_with_claude`, `BudgetSnapshot`).
`app/src-tauri/src/main.rs` · present · SHELL-1: the Tauri app's entry: opens the one window, registers the commands and starts the satellite, budget refresh, GitHub poll (with the autopilot passes) and loadout threads.
```
