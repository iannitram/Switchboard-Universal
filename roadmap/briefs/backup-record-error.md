What: AUTO-5, BAK-2. `record_outcomes` (crates/core/src/backup_run.rs) records each repo's weekly backup outcome in Waiting on you; when that record fails it puts the record's error in place of the outcome, so the weekly report's row for the repo is `error` with a text about the items file and nothing says the backup itself was written, or refused. The row stays an error (the pass did fail at something, and the weekly report must fail); its text now says both things. In `record_outcomes`, when `record` fails for an outcome that was `Ok`, pass back `CoreError::Io` holding `<repo>: the backup was written, but it could not be recorded in Waiting on you: <the record's error>` for `BackupOutcome::Written`, and `<repo>: the backup was refused (<why>), and that could not be recorded in Waiting on you: <the record's error>` for `BackupOutcome::Refused(why)`. An outcome that came in as an error is passed back as it came. `add_backups` (crates/core/src/autopilot/run.rs) needs no change: it puts the error's text in the row's `note` and in the report's errors. Bring the doc comment of `record_outcomes` in line. Write the test first in the new file crates/core/tests/backup_record_error.rs: the helpers `written` and `refused` of crates/core/tests/backup_run_weekly.rs build the outcomes, and a `record` that fails on every platform is had by making `<data>/waiting` a file before the call. Update the `docs/code-map.md` line of each source file you change (find it by file name; line numbers move; a line stays under 400 bytes) and keep the code map tests green.

Where (change only these):
- `crates/core/src/backup_run.rs`
- `crates/core/tests/backup_record_error.rs`
- `docs/code-map.md`

Locked tests (must pass unedited):
- `crates/core/tests/backup_run_weekly.rs`
- `crates/core/tests/auto_weekly_run.rs`

Size: Easy (Rust and, where a file under `app/` is listed, the face; any platform)

Done when:
1. With `<data>/waiting` a file, `record_outcomes` over one written backup of `owner/alpha` gives for it `Err(CoreError::Io(text))` where `text` starts `owner/alpha: the backup was written, but it could not be recorded in Waiting on you: `.
2. Over one refused backup with the reason `why` it gives `Err(CoreError::Io(text))` where `text` starts `owner/alpha: the backup was refused (why), and that could not be recorded in Waiting on you: `.
3. A second repo in the same call whose record also fails gets its own error; an outcome that came in as an error is passed back with its own text, unchanged.
4. `autopilot::run::add_backups` over that result gives the row `outcome: "error"` with the text in `note`, and the report is failed.
5. `backup_run_weekly.rs`, `backup_run.rs` and `auto_weekly_run.rs` pass unedited.
6. Every `verify` command gives its expected result, and the `tools/ci.sh` part for what changed passes; the output is in the PR body.

Verify:
- `cargo test -p switchboard-core --test backup_record_error` (fail-before)
- `tools/ci.sh rust` (pass)

Roadmap node: `roadmap/nodes/backup-record-error.json` (wave 11 of `ROADMAP.md`, "Build waves"). Made on 2026-12-24 from the `unspecified:` gap `backup-record-error`, after reading the code: no ruling of the owner's is needed to build it.

## Qwen brief
Expectation: the "Done when" list above, item by item.
Code map snippet:
```
`crates/core/src/backup_run.rs` · present · Back up one repo or all as rows for the app and CLI, and the recorded weekly backup, a refusal adding its Waiting on you item (BAK-W, BAK-2, AUTO-5): `run_one`, `run_all`, `record`, `record_outcomes`, `backup_all_recorded`, `repos`, `folder`, `BackupRow`.
```
