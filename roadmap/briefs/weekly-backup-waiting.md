What: BAK-2, AUTO-5. The weekly backup calls `backup::backup_all` directly (the `backup:` closure in app/src-tauri/src/main.rs `autopilot_after_poll`, and `real_backup` in crates/cli/src/autopilot.rs), so it never reaches `backup_run::record`: a refused weekly backup raises no Waiting on you item and a good one never clears an old one. In crates/core/src/backup_run.rs add `pub fn record_outcomes(data_dir, backups, outcomes: Vec<RepoBackup>, now) -> Vec<RepoBackup>`, which calls `record` for every `Ok` outcome and passes the list back (a repo whose `record` fails gets that error as its `Err`), and `pub fn backup_all_recorded(settings, data_dir, repos, now) -> Result<Vec<RepoBackup>, CoreError>`, which is `backup::backup_all` then `record_outcomes`. Call `backup_all_recorded` from both places; `real_backup` takes the data folder from `cli::data_dir()` and fails with `CoreError::MissingPath` when there is none. Update the `docs/code-map.md` line of each source file you change (find it by file name; line numbers move) and keep the code map tests green.

Where (change only these):
- `crates/core/src/backup_run.rs`
- `app/src-tauri/src/main.rs`
- `crates/cli/src/autopilot.rs`
- `crates/core/tests/backup_run_weekly.rs`
- `docs/code-map.md`

Locked tests (must pass unedited):
- `crates/core/tests/backup_run.rs`
- `crates/cli/tests/autopilot_cli.rs`

Size: Medium (Rust and, where a file under `app/` is listed, the face; any platform)

Done when:
1. `record_outcomes` with a `Refused` outcome puts the `Source::RefusedBackup { repo }` item in `<data>/waiting/local.json`.
2. `record_outcomes` with a `Written` outcome removes that repo's refused item.
3. An `Err` outcome is passed back unchanged and touches no item; the other repos are still recorded.
4. Neither main.rs nor crates/cli/src/autopilot.rs calls `backup::backup_all` any more; both call `backup_run::backup_all_recorded`.
5. `backup_run.rs`, `auto_weekly_run.rs` and `crates/cli/tests/autopilot_cli.rs` pass unedited.
6. Every `verify` command gives its expected result, and the `tools/ci.sh` part for what changed passes; the output is in the PR body.

Verify:
- `cargo test -p switchboard-core --test backup_run_weekly` (fail-before)
- `tools/ci.sh rust` (pass)
- `tools/ci.sh app` (pass)

Roadmap node: `roadmap/nodes/weekly-backup-waiting.json` (wave 7 of `ROADMAP.md`, "Build waves"). Found by the 2026-12-23 Spec check: the Must's code is written and tested but no face calls it, or the two sides disagree.
