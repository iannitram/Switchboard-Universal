What: `specs/roadmap-run.json`, step `lint-roadmap`: its `done_when` check ends `, every features: id has a node`, which promises that a feature with no node fails the lint. The lint only warns (`feature_without_node` in crates/core/src/roadmap/graph.rs), and ROADMAP.md, 'The roadmap graph', settles it: 'A feature with no node is a warning.' A feature whose work is done or not planned yet has no node, so an error would fail this repo's own roadmap. Reword the check to what the lint does: in that one `check` string replace `, every features: id has a node` with `; a features: id with no node is a warning and does not fail the step`. Change nothing else in the file: no step, no state, no other check, and every other line stays byte for byte. The lint's code and `crates/core/tests/roadmap_graph.rs` (`feature_without_node_is_reported_as_a_warning`) stay as they are. This is a `task` node: it changes one Spec file and no code, so there is no code map line to update.

Where (change only these):
- `specs/roadmap-run.json`

Locked tests (must pass unedited):
- `crates/core/tests/runner_spec.rs`
- `crates/core/tests/roadmap_graph.rs`

Size: Easy (Rust and, where a file under `app/` is listed, the face; any platform)

Done when:
1. `grep -c 'every features: id has a node' specs/roadmap-run.json` prints 0 and `grep -c 'a features: id with no node is a warning' specs/roadmap-run.json` prints 1.
2. `git diff --stat` names only `specs/roadmap-run.json`, with one line changed.
3. `cargo run -q -p switchboard-cli -- spec validate specs/roadmap-run.json` prints `specs/roadmap-run.json: valid` and exits 0.
4. `cargo test -p switchboard-core --test runner_spec --test roadmap_graph --test roadmap_run_live` passes.
5. Every `verify` command gives its expected result, and the `tools/ci.sh` part for what changed passes; the output is in the PR body.

Verify:
- `test "$(grep -c 'every features: id has a node' specs/roadmap-run.json)" -eq 0` (fail-before)
- `cargo run -q -p switchboard-cli -- spec validate specs/roadmap-run.json` (pass)
- `cargo test -p switchboard-core --test runner_spec --test roadmap_graph` (pass)

Roadmap node: `roadmap/nodes/lint-feature-node.json` (wave 12 of `ROADMAP.md`, "Build waves"). Made on 2026-12-24 from the `unspecified:` gap `lint-feature-node`, after reading the code: no ruling of the owner's is needed to build it.

## Qwen brief
Expectation: the "Done when" list above, item by item.
Code map snippet:
```
(no code map line: this node changes no source file that has one)
```
