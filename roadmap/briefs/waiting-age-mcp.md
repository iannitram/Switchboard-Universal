What: GH-1, MCP-1. The MCP `waiting` tool answers the items as its first content block and `{"warnings": [...]}` as a second when there are any; the snapshot's age the core answer holds (`WaitingAnswer.age_minutes`) is dropped. Send it as one more content block, the last: `{"ageMinutes": <n>}`, only when the age is not `None`. (1) crates/cli/src/mcp.rs: add to `trait ReadCore` a third method with a default body, so the fakes in the locked tests still compile: `fn call_with_notes(&self, tool: &str, args: &Value) -> Result<(Value, Vec<Warning>, Option<Value>), ErrorBody> { self.call_with_warnings(tool, args).map(|(answer, warnings)| (answer, warnings, None)) }`; the third part is a JSON object of facts about the read, or `None`. `read_call` calls `call_with_notes` and, after the warnings block, pushes `{ "type": "text", "text": <the note as JSON text> }` when there is a note. (2) crates/cli/src/main.rs, `impl mcp::ReadCore for Core`: move the body of `call_with_warnings` into `call_with_notes`; every tool gives `None` but `waiting`, which gives `answer.age_minutes.map(|n| json!({ "ageMinutes": n }))` (read it before `answer.items` is moved). `call_with_warnings` becomes `self.call_with_notes(tool, args).map(|(answer, warnings, _)| (answer, warnings))`. (3) crates/cli/src/autopilot.rs: the read core that wraps another (the `impl` whose `call_with_warnings` ends in `other => self.reads.call_with_warnings(other, args)`) gets the same `call_with_notes`: its own three tools with `None`, every other tool passed to `self.reads.call_with_notes`. (4) crates/cli/tests/mcp_warnings.rs is a locked test that counts the blocks of `waiting`; change only these three numbers: in `a_corrupt_snapshot_adds_a_second_content_item_naming_the_file`, `assert_eq!(content.len(), 2, ...)` becomes 3 and `assert_eq!(limited.len(), 2)` becomes 3; in `with_no_corrupt_file_there_is_exactly_one_content_item`, `assert_eq!(content.len(), 1, ...)` becomes 2. Every other assertion there holds as written (the items stay block 0, the warnings block 1). Write the new test first in crates/cli/tests/mcp_waiting_age.rs, with the helpers `data_dir`, `command` and `content_from` copied from mcp_warnings.rs. The tool list and its schemas do not change, so `mcp_registry.rs`, `crates/core/src/faces.rs` and `crates/core/tests/faces_registry.rs` are not touched. Update the `docs/code-map.md` line of each source file you change (find it by file name; line numbers move; a line stays under 400 bytes) and keep the code map tests green.

Where (change only these):
- `crates/cli/src/mcp.rs`
- `crates/cli/src/main.rs`
- `crates/cli/src/autopilot.rs`
- `crates/cli/tests/mcp_warnings.rs`
- `crates/cli/tests/mcp_waiting_age.rs`
- `docs/code-map.md`

Locked tests (must pass unedited):
- `crates/cli/tests/mcp_read.rs`
- `crates/cli/tests/autopilot_mcp.rs`

Size: Medium (Rust and, where a file under `app/` is listed, the face; any platform)

Done when:
1. With one stored snapshot, the `waiting` reply's last content block parses to an object whose only key is `ageMinutes`, a whole number; block 0 is still the items array.
2. With a snapshot file that does not read beside a good one, the blocks are the items, `{"warnings": [...]}` and `{"ageMinutes": n}`, in that order.
3. With no snapshot and one local item the reply has exactly one block.
4. The `sky`, `star`, `constellation`, `reports`, `budget` and `errors` replies have the blocks they had.
5. `mcp_read.rs`, `mcp_robust.rs`, `face_parity_mcp.rs`, `autopilot_mcp.rs` and `mcp_registry.rs` pass unedited; `mcp_warnings.rs` passes with only the three numbers changed.
6. Every `verify` command gives its expected result, and the `tools/ci.sh` part for what changed passes; the output is in the PR body.

Verify:
- `cargo test -p switchboard-cli --test mcp_waiting_age` (fail-before)
- `cargo test -p switchboard-cli --test mcp_warnings` (pass)
- `tools/ci.sh rust` (pass)

Roadmap node: `roadmap/nodes/waiting-age-mcp.json` (wave 8 of `ROADMAP.md`, "Build waves"). Made on 2026-12-24 from the `unspecified:` gap `seen-cli-refresh`, after reading the code: no ruling of the owner's is needed to build it.
