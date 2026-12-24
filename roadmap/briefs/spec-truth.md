What: Bring SPEC.md's wording in line with what is built, where the 2026-12-23 Spec check found the two apart and no code change is wanted. Edit only the sentences named in `expectations`; change no Must's meaning, and leave every Must that waits on a wave 7 node or an `unspecified:` item of ROADMAP.md as it is. It follows `spec-musts` and `spec-fold`, which reword the same file, so find each place by its Must id or opening words, not by line number.

Where (change only these):
- `SPEC.md`
- `specs/roadmap-run.json`
- `CHANGELOG.md`

Size: Medium (Rust and, where a file under `app/` is listed, the face; any platform)

Done when:
1. FD-2 says a failed local labeller falls back to a paid model (`frontdoor/labeller.rs` `PaidLabeller`), not only 'a small model in a llama-swap group'.
2. The two places that say the Sky is SVG and that the window has five views say what is built: a three.js sky with an SVG fallback (`app/src/views/Sky.tsx`), and the views in `app/src/views/index.ts`.
3. MCP-2 says a role adds read tools as well as write tools (`errors` for the satellite, `autopilot_status` for the Project Manager and the satellite).
4. CLI-3 no longer says 'without a flag its only writes are CLI-2's' in the same cell that lists `confirm restore --into`, the archive and restore requests and `drop`.
5. 'How data travels' says Reports also read the fleet done cards, the ledger and the chat threads, and Waiting on you also reads `waiting/local.json`.
6. CORE-3 does not promise a merge button in the window: the registry in `crates/core/src/faces.rs` has no Tauri `merge` command.
7. Testing decisions says CI builds and tests the core, the CLI and the face on GitHub runners; only the AppImage is built inside the build container.
8. The dark stars paragraph no longer says `runner` has no issues, and `specs/roadmap-run.json` marks `lint-roadmap` as existing.
9. Unknown U2 reads as answered (the React ports are in `app/src/brocrew/`).
10. `tools/ci.sh rust` and `tools/ci.sh lint` pass.
11. Every `verify` command gives its expected result, and the `tools/ci.sh` part for what changed passes; the output is in the PR body.

Verify:
- `tools/ci.sh rust` (pass)
- `tools/ci.sh lint` (pass)

Roadmap node: `roadmap/nodes/spec-truth.json` (wave 7 of `ROADMAP.md`, "Build waves"). Found by the 2026-12-23 Spec check: the Must's code is written and tested but no face calls it, or the two sides disagree.
