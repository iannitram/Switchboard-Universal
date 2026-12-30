What: BAK-3. A restore that holds part of its work back is confirmed twice. The second confirm (`Pass::Held`) into a new repo writes without the full manifest check (`read_backup`) the first pass makes, and a weekly backup may have replaced the folder between the two confirms. My ruling of 2026-12-25: the second step repeats the full check and refuses if the backup changed; I start again. In crates/core/src/backup.rs: (1) `Made` gains `#[serde(default, skip_serializing_if = "String::is_empty")] pub taken_at: String` (doc: the `taken_at` of the backup manifest the whole pass read; empty in a record written before the field). Every `Made { .. }` in the tests ends in `..Made::default()` or is `Made::default()`; give each `Made` literal in backup.rs the field. (2) Every `Pass::Whole` run that returns a `Made` (the restore over the live repo and the restore into a new repo) sets `taken_at` to the `taken_at` of the manifest `read_backup(dir)` gave it. (3) Every `Pass::Held(made)` run, over the live repo (`restore_held_over_live_from`) and into a new repo (the `Pass::Held` arm of `restore_to_new_marked_from`), first calls `read_backup(dir)?` (the full check; its error is returned as it is and nothing is written) and then, when `made.taken_at` is not empty and differs from the manifest's `taken_at`, returns `CoreError::Refused` with exactly `restore <repo>: the backup changed since the first confirm (taken <made.taken_at>, now <manifest.taken_at>); drop this request and ask for the restore again`, where `<repo>` is the repo the backup is of. Nothing is queued, pushed or closed before that check. An empty `made.taken_at` (an older record) runs the check and goes on. (4) crates/core/src/confirm.rs needs no change if the record it keeps is the `Made` it was given; read `HeldRecords` and say so in the PR, or pass the field through if it is rebuilt there. Write the tests first in the new file crates/core/tests/restore_held_check.rs; crates/core/tests/restore_issues.rs and restore_history.rs are the model for a backup folder, the fleet stub and the two passes. Update the `docs/code-map.md` line of each source file you change (find it by file name; line numbers move; a line stays under 400 bytes) and keep the code map tests green.

Where (change only these):
- `crates/core/src/backup.rs`
- `crates/core/src/confirm.rs`
- `crates/core/tests/restore_held_check.rs`
- `docs/code-map.md`

Locked tests (must pass unedited, except where "What" names an edit):
- `crates/core/tests/restore_issues.rs`
- `crates/core/tests/restore_history.rs`
- `crates/core/tests/confirm_reread.rs`
- `crates/core/tests/confirm_guarded.rs`

Size: Medium (Rust and, where a file under `app/` is listed, the face; any platform)

Done when:
1. The `Made` a whole pass returns carries the manifest's `taken_at`; serialised, a `Made` with an empty `taken_at` has no such key, and a record without the key loads.
2. A held pass over the same backup goes through as before.
3. A held pass after the backup folder was replaced by one with another `taken_at` returns `CoreError::Refused` with the text in `what`, and the fleet stub's log shows no queue call for it.
4. A held pass over a backup whose manifest no longer matches its files returns `read_backup`'s error and queues nothing; this holds for the restore into a new repo too.
5. A held pass given a `Made` with an empty `taken_at` runs the check and goes on.
6. `restore_issues.rs`, `restore_history.rs`, `confirm_reread.rs` and `confirm_guarded.rs` pass unedited.
7. Every `verify` command gives its expected result, and the `tools/ci.sh` part for what changed passes; the output is in the PR body.

Verify:
- `cargo test -p switchboard-core --test restore_held_check` (fail-before)
- `tools/ci.sh rust` (pass)

Roadmap node: `roadmap/nodes/held-restore-check.json` (wave 15 of `ROADMAP.md`, "Build waves"). Made on 2026-12-25 from the owner's ruling of that day, number 10 (the second step repeats the full check; refuse if changed), on the `unspecified:` gap `held-restore-check`.

## Qwen brief
- Target tier: medium (`Gemini Helium (High)` / local `Qwen4-35B-A3B`).
- Expectation: the "Done when" list above, item by item (see `ROADMAP.md` "Surgical Wave & Unit Specifications" for full contracts and guardrails).
- Code map snippet:
```
`crates/core/src/backup.rs` · present · Latest repo backup (BAK-1), overwrite guard (BAK-2) and restore (BAK-3, held pass re-checking `Made::taken_at`): `backup_repo`, `backup_all`, `restore_over_live`, `restore_held_over_live`, `restore_to_new`, `Marks`, `Made`.
```
