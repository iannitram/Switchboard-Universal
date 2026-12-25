What: AUTO-7. `autopilot::instructions::place` writes an instruction file into a job's worktree and has no caller. My ruling of 2026-12-25: a job's instructions go in its prompt, the file-placing code is removed and the Spec is reworded. (1) crates/core/src/autopilot/instructions.rs: delete `place` and every private function only it uses (`relative_name`, `is_tracked`, `exclude_path`, `add_exclude_line`, `make_parent`, `git`, `git_err`, `io_err`) and the `use` lines left unused. Keep `drifted` and `normalized` as they are. The `//!` header becomes: `AUTO-8: a hand-kept copy of the instruction source that differs from it is drift (`drifted`). Not wired yet: `drifted` has no caller outside tests. AUTO-7: no instruction file is placed in a worktree; a job's instructions go in its prompt.` (2) Delete the test file crates/core/tests/auto_place.rs (it tests only `place`). crates/core/tests/auto_drift.rs stays and passes unedited. (3) SPEC.md, the AUTO-7 row only: its first cell becomes `WHEN the core starts a job, THE CORE SHALL give the job's CLI its instructions in the job's prompt; it writes no instruction file into a worktree and never touches a tracked file.`; its "Done looks like" cell `git status` in the worktree stays clean; `files_allowed` is not tripped. Planned: which words the prompt carries is not ruled yet.`; its check cell `Core test of each prompt the core writes, once the words are ruled.` The AUTO-8 row does not change. Write no issue number. (4) docs/code-map.md: the `crates/core/src/autopilot/instructions.rs` line says the file names drifted copies (AUTO-8, `drifted`; only tests call it) and no longer names `place`. Which words a prompt must carry, and whether AUTO-8 stays, are open questions in `unspecified:`; this node changes no prompt. Update the `docs/code-map.md` line of each source file you change (find it by file name; line numbers move; a line stays under 400 bytes) and keep the code map tests green.

Where (change only these):
- `crates/core/src/autopilot/instructions.rs`
- `crates/core/tests/auto_place.rs`
- `SPEC.md`
- `docs/code-map.md`

Locked tests (must pass unedited, except where "What" names an edit):
- `crates/core/tests/auto_drift.rs`

Size: Easy (Rust and, where a file under `app/` is listed, the face; any platform)

Done when:
1. `grep -c 'pub fn' crates/core/src/autopilot/instructions.rs` is 1 (`drifted`), and the file no longer names `Command`.
2. `crates/core/tests/auto_place.rs` is gone; `auto_drift.rs` passes unedited.
3. SPEC.md's AUTO-7 row reads as `what` gives it; AUTO-8 and every other row are unchanged.
4. The code map line of `instructions.rs` does not name `place`.
5. `tools/ci.sh rust` passes with no unused-import or dead-code warning from that file.
6. Every `verify` command gives its expected result, and the `tools/ci.sh` part for what changed passes; the output is in the PR body.

Verify:
- `! grep -q 'pub fn place' crates/core/src/autopilot/instructions.rs && test ! -e crates/core/tests/auto_place.rs` (fail-before)
- `cargo test -p switchboard-core --test auto_drift` (pass)
- `tools/ci.sh rust` (pass)
- `tools/ci.sh lint` (pass)

Roadmap node: `roadmap/nodes/instruction-place-out.json` (wave 13 of `ROADMAP.md`, "Build waves"). Made on 2026-12-25 from the owner's ruling of that day, number 18 (instructions go in the prompt; the file-placing code is removed), on the `unspecified:` gap `instruction-files`.

## Qwen brief
Expectation: the "Done when" list above, item by item.
Code map snippet:
```
`crates/core/src/autopilot/instructions.rs` · present · Writes a worktree's untracked instruction file and names drifted copies (AUTO-7, AUTO-8): `place`, `drifted`; only tests call them.
```
