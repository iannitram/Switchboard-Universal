What: Four places still make room for `app/src/dev-core.ts`, a file that is gone (the face has one core wrapper, `app/src/core.ts`), and one comment calls the core a skeleton. Change exactly these. (1) tools/arch_lint.py, `face_findings`: `if rel in {"app/src/core.ts", "app/src/dev-core.ts"} or re.search(` becomes `if rel == "app/src/core.ts" or re.search(`. (2) tools/test_arch_lint.py, `setUp`: delete the line that writes `app/src/dev-core.ts`. (3) crates/core/src/parity.rs, the doc comment of `face_bypasses`: `Only the core wrappers (core.ts, dev-core.ts) may do any of these.` becomes `Only the core wrapper (core.ts) may do any of these.` (4) crates/core/tests/face_parity.rs, `bypasses_in`: the filter `path != "app/src/core.ts" && path != "app/src/dev-core.ts"` becomes `path != "app/src/core.ts"`, and the comment above the function, `Only the core wrappers may.`, becomes `Only the core wrapper may.`; this is a locked test and nothing else in it changes. (5) crates/core/src/lib.rs: the comment `// Skeleton only: stubs take arguments they don't read yet. Remove once the last stub is filled.` becomes `// No stub is left. The allow stays for the functions that have no caller yet (ROADMAP.md, unspecified:); take it out when clippy passes without it.` and the `#![allow(unused_variables, dead_code)]` line under it stays. First add one test to tools/test_arch_lint.py: a file `app/src/dev-core.ts` that calls `fetch` is a finding like any other face file, and `app/src/core.ts` holding the same line is none (the model is `test_face_io_rule_fails_with_invoke_fix_then_passes`). `settings::temp_path` is its own node, `settings-temp-path`. Update the `docs/code-map.md` line of each source file you change (find it by file name; line numbers move; a line stays under 400 bytes) and keep the code map tests green.

Where (change only these):
- `tools/arch_lint.py`
- `tools/test_arch_lint.py`
- `crates/core/src/parity.rs`
- `crates/core/tests/face_parity.rs`
- `crates/core/src/lib.rs`
- `docs/code-map.md`

Size: Easy (Rust and, where a file under `app/` is listed, the face; any platform)

Done when:
1. `grep -rn 'dev-core' tools/arch_lint.py crates/core/src crates/core/tests` finds nothing; in tools/test_arch_lint.py only the new test names it.
2. The new test: `app/src/dev-core.ts` holding `const answer = await fetch('/data');` gives a finding from `arch_lint.face_findings`; `app/src/core.ts` holding the same line gives none.
3. `grep -c 'Skeleton only' crates/core/src/lib.rs` prints 0, and the `#![allow(unused_variables, dead_code)]` line is still there.
4. `python3 -I tools/arch_lint.py` passes on the repo; `tools/ci.sh lint` passes.
5. `cargo test -p switchboard-core --test face_parity` passes with only the filter and its comment changed.
6. Every `verify` command gives its expected result, and the `tools/ci.sh` part for what changed passes; the output is in the PR body.

Verify:
- `test "$(grep -rn 'dev-core' tools/arch_lint.py crates/core/src crates/core/tests | wc -l)" -eq 0` (fail-before)
- `tools/ci.sh lint` (pass)
- `tools/ci.sh rust` (pass)

Roadmap node: `roadmap/nodes/stale-mentions.json` (wave 12 of `ROADMAP.md`, "Build waves"). Made on 2026-12-24 from the `unspecified:` gap `stale-mentions`, after reading the code: no ruling of the owner's is needed to build it.

## Qwen brief
Expectation: the "Done when" list above, item by item.
Code map snippet:
```
`crates/core/src/parity.rs` · present · The face parity check: every Tauri command has a CLI or MCP counterpart or a `ui_only` reason; `read_handlers`, `face_calls`, `face_bypasses`, `problems`.
`crates/core/src/lib.rs` · present · The crate root of the one library the GUI, CLI and MCP faces call: declares its public modules and re-exports `CoreError`, `ErrorBody` and `ErrorCode`.
```
