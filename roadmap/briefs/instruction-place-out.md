What: AUTO-7, AUTO-8. crates/core/src/autopilot/instructions.rs holds `place`, which writes an instruction file into a job's worktree, and `drifted`, which compares hand-kept copies with an instruction source; neither has a caller. My rulings of 2026-12-25: a job's instructions go in its prompt and the file-placing code is removed; AUTO-8 leaves the Spec, its id is not used again, and `drifted` and its test are removed (no file is placed, so there is no copy to compare). (1) Delete the file crates/core/src/autopilot/instructions.rs and the line `pub mod instructions;` in crates/core/src/autopilot/mod.rs. (2) Delete the test files crates/core/tests/auto_place.rs and crates/core/tests/auto_drift.rs (they test only that file). (3) tools/arch_lint.py: delete the line `"crates/core/src/autopilot/instructions.rs",` from `SPAWN_ALLOWLIST`. (4) SPEC.md, the autopilot table only. The AUTO-7 row: its first cell becomes `WHEN the core starts a job, THE CORE SHALL give the job's CLI its instructions in the job's prompt; it writes no instruction file into a worktree and never touches a tracked file.`; its "Done looks like" cell ``git status` in the worktree stays clean; `files_allowed` is not tripped. Planned: the prompt carries the target repo's `AGENTS.md` at its top.`; its check cell `Core test of the prompt the core writes for a job, once it carries the repo's rules.` Delete the whole AUTO-8 row. AUTO-9 keeps its number and no other row changes. After the table (the AUTO-9 row, then one blank line) add the line `AUTO-8 was removed on 2026-12-25; its number is not used again.` followed by a blank line. Write no issue number. (5) docs/code-map.md: delete the `crates/core/src/autopilot/instructions.rs` line, and in the Layout block's `src/autopilot/` line take `instructions, ` out of the list. No test pins the number of Musts (nothing under crates, app or tools reads SPEC.md's rows), so no count moves. After this node `grep -rn 'drifted' crates/core/src/autopilot` finds nothing; `drifted` in crates/core/src/read/sky.rs and the CLI's `sky` output is the Sky's drift count, another thing, and stays. The words the prompt carries are the next node, `prompt-agents`; this node changes no prompt. Update the `docs/code-map.md` line of each source file you change (find it by file name; line numbers move; a line stays under 400 bytes) and keep the code map tests green.

Where (change only these):
- `crates/core/src/autopilot/instructions.rs`
- `crates/core/src/autopilot/mod.rs`
- `crates/core/tests/auto_place.rs`
- `crates/core/tests/auto_drift.rs`
- `tools/arch_lint.py`
- `SPEC.md`
- `docs/code-map.md`

Locked tests (must pass unedited, except where "What" names an edit):
- `crates/core/tests/code_map_structure.rs`

Size: Easy (Rust and, where a file under `app/` is listed, the face; any platform)

Done when:
1. `crates/core/src/autopilot/instructions.rs`, `crates/core/tests/auto_place.rs` and `crates/core/tests/auto_drift.rs` are gone, and `crates/core/src/autopilot/mod.rs` no longer names `instructions`.
2. `grep -rn 'instructions' tools/arch_lint.py docs/code-map.md` finds nothing, and the code map tests pass.
3. SPEC.md's AUTO-7 row reads as `what` gives it; there is no AUTO-8 row; the line `AUTO-8 was removed on 2026-12-25; its number is not used again.` follows the autopilot table; AUTO-9 and every other row are unchanged.
4. `grep -c '^| AUTO-' SPEC.md` is 8.
5. `tools/ci.sh rust` and `tools/ci.sh lint` pass.
6. Every `verify` command gives its expected result, and the `tools/ci.sh` part for what changed passes; the output is in the PR body.

Verify:
- `test ! -e crates/core/src/autopilot/instructions.rs && test ! -e crates/core/tests/auto_place.rs && test ! -e crates/core/tests/auto_drift.rs && ! grep -q '^| AUTO-8 ' SPEC.md` (fail-before)
- `tools/ci.sh rust` (pass)
- `tools/ci.sh lint` (pass)

Roadmap node: `roadmap/nodes/instruction-place-out.json` (wave 13 of `ROADMAP.md`, "Build waves"). Made on 2026-12-25 from the owner's ruling of that day, number 18 (instructions go in the prompt; the file-placing code is removed), on the `unspecified:` gap `instruction-files`. Changed on 2026-12-25 by the owner's second set of rulings that day, ruling 31 (AUTO-8 leaves the Spec; `drifted` and its test are removed): the whole file `instructions.rs` goes, with both tests and the AUTO-8 row.

## Qwen brief
Expectation: the "Done when" list above, item by item.
Code map snippet:
```
`crates/core/src/autopilot/instructions.rs` · present · Writes a worktree's untracked instruction file and names drifted copies (AUTO-7, AUTO-8): `place`, `drifted`; only tests call them.
```
