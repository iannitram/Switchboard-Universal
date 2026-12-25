What: AUTO-7. A job's prompt says only its task. My ruling of 2026-12-25: the instructions a job's prompt carries are the target repo's `AGENTS.md`, read for each job and put at the top of the prompt; nothing is added when the repo has none. Every prompt the core writes for a job goes to disk in one place: `write_job` in crates/core/src/autopilot/passes.rs writes the brief to `<jobs_dir>/<id>.md`, for `FleetStarter::start` (the review jobs and the Project Manager jobs) and for `unit::job::write`. The job's worktree does not exist yet when the prompt is written (`fleet run` makes it), and the starter has no GitHub transport, so the file is read from this machine's clone of the repo, `<dev_root>/<name>`, the folder `write_job` already names as the job's `clone`. (1) Add, right above `write_job`, `pub fn with_repo_rules(clone: &Path, repo: &str, brief: &str) -> String`: it reads `<clone>/AGENTS.md` with `std::fs::read_to_string`; when that fails for any reason (no clone, no file, bytes that are not UTF-8), or the text is empty after `trim()`, it answers `brief.to_string()`; otherwise exactly `format!("The rules of {repo}, from its AGENTS.md:\n\n{}\n\nYour task:\n\n{brief}", text.trim())`. There is no size bound: nothing in the core limits a prompt's length, and the file is the repo's own. (2) `write_job` writes `with_repo_rules(&dev_root.join(name), repo, brief)` to the `.md` file where it writes `brief` today; nothing else in it changes (`name` is worked out a few lines above the write already). Its doc comment, and one sentence in the file's `//!` header, say that a job's prompt starts with the target repo's `AGENTS.md` when this machine's clone has one (AUTO-7). A held chat ask sent as a fleet job (`frontdoor::ask::send_as_job`) names no repo and does not change. (3) SPEC.md. The AUTO-7 row: its first cell becomes `WHEN the core starts a job, THE CORE SHALL put the target repo's `AGENTS.md`, read from this machine's clone of the repo when the job is written, at the top of the job's prompt, and add nothing when the repo has none; it writes no instruction file into a worktree and never touches a tracked file.`; its "Done looks like" cell ``git status` in the worktree stays clean; `files_allowed` is not tripped; the prompt begins with the repo's rules.`; its check cell `Core test: a job written for a clone with an `AGENTS.md` has it at the top of its prompt; one for a clone without has the brief alone.` In the U6 row replace the sentence `Which words the prompt carries is still to be ruled.` with `The words are the target repo's `AGENTS.md`, put at the top of the prompt (AUTO-7).` No other row changes; write no issue number. Write the tests first in the new file crates/core/tests/auto_prompt_agents.rs (a temp folder as `temp_dir` in crates/core/tests/auto_after_poll_review.rs makes one; `review_fleet_job("iannitram/demo", 7, 12, Rung::Easy, "qwen", "chatgpt")` is a job to write). The locked tests write jobs over a dev root that has no clone, so their prompts stay the brief alone. Update the `docs/code-map.md` line of each source file you change (find it by file name; line numbers move; a line stays under 400 bytes) and keep the code map tests green.

Where (change only these):
- `crates/core/src/autopilot/passes.rs`
- `crates/core/tests/auto_prompt_agents.rs`
- `SPEC.md`
- `docs/code-map.md`

Locked tests (must pass unedited, except where "What" names an edit):
- `crates/core/tests/auto_after_poll_review.rs`
- `crates/core/tests/unit_job.rs`
- `crates/core/tests/auto_fleet_job_logs.rs`
- `crates/core/tests/auto_headless_run.rs`

Size: Easy (Rust and, where a file under `app/` is listed, the face; any platform)

Done when:
1. `with_repo_rules(clone, "o/demo", "Do it.\n")`, with `<clone>/AGENTS.md` holding `Rule one.\n\n`, is exactly `The rules of o/demo, from its AGENTS.md:\n\nRule one.\n\nYour task:\n\nDo it.\n`.
2. With no `AGENTS.md` in the clone, with no clone folder at all, and with an `AGENTS.md` of only spaces and newlines, it is `Do it.\n`.
3. An `AGENTS.md` whose bytes are `0xff 0xfe` (not UTF-8) adds nothing.
4. `write_job` over a dev root whose `demo` folder has an `AGENTS.md`: the `.md` file starts with `The rules of iannitram/demo, from its AGENTS.md:` and ends with the brief; the job file's `prompt_file` and `clone` are as before.
5. `write_job` over a dev root with no `demo` folder writes the brief alone.
6. SPEC.md's AUTO-7 row and the U6 row read as `what` gives them, every cell at most 800 characters; no other row changed.
7. `auto_after_poll_review.rs`, `unit_job.rs`, `auto_fleet_job_logs.rs` and `auto_headless_run.rs` pass unedited.
8. Every `verify` command gives its expected result, and the `tools/ci.sh` part for what changed passes; the output is in the PR body.

Verify:
- `cargo test -p switchboard-core --test auto_prompt_agents` (fail-before)
- `tools/ci.sh rust` (pass)
- `tools/ci.sh lint` (pass)

Roadmap node: `roadmap/nodes/prompt-agents.json` (wave 13 of `ROADMAP.md`, "Build waves"). Made on 2026-12-25 from the owner's ruling of that day, number 30 (the instructions are the target repo's AGENTS.md, read per job and put at the top of the prompt), on the `unspecified:` gap `prompt-instructions`.

## Qwen brief
Expectation: the "Done when" list above, item by item.
Code map snippet:
```
`crates/core/src/autopilot/passes.rs` · present · The review, roadmap, merge and weekly passes, and the job starter behind them (AUTO-2 to AUTO-5): `after_poll_with`, `merge_pass`, `weekly_run_with`, `record_refused_merges`, `JobStarter`, `FleetStarter`.
```
