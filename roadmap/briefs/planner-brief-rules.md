What: AUTO-2 says the Project Manager job writes one brief per issue and GH-4 says the Roadmap files its issues in staggered batches through the queue; the prompt asks for neither. My ruling of 2026-12-25: enforce both in the planner's prompt. In crates/core/src/autopilot/passes.rs, `pm_brief(repo, task)`: after the line that ends `written in the owner's first person.\n` add two more lines to the format string, so its last three lines are exactly: `File every new issue, label or comment through `fleet ghq add-batch` (never `gh issue create`), sized and labelled by RUBRIC.md, written in the owner's first person.\nWrite one brief per issue: an issue's body is the whole brief its builder gets, and no brief covers two issues.\nAdd new issues to the queue in batches of at most 5 issues per `fleet ghq add-batch` call; the queue spaces them out.\n` (each `\n` is a line end in the Rust string, as in the lines already there). `ROADMAP_TASK`, `DRIFT_TASK` and `pm_job` do not change. crates/core/tests/auto_roadmap_pass.rs pins the prompt in the test `the_pm_brief_says_who_what_and_how_it_files`: edit only the expected string of its first `assert_eq!` to the new text (the two new lines after the `File every new issue ...` line); change nothing else in that file. Edit that test first and see it fail. The doc comment of `pm_brief` says it names who the job is, the task, how it files, the one-brief-per-issue rule and the batch size. Update the `docs/code-map.md` line of each source file you change (find it by file name; line numbers move; a line stays under 400 bytes) and keep the code map tests green.

Where (change only these):
- `crates/core/src/autopilot/passes.rs`
- `crates/core/tests/auto_roadmap_pass.rs`
- `docs/code-map.md`

Locked tests (must pass unedited, except where "What" names an edit):
- `crates/core/tests/auto_roadmap_pass.rs`
- `crates/core/tests/auto_weekly_run.rs`

Size: Easy (Rust and, where a file under `app/` is listed, the face; any platform)

Done when:
1. `pm_brief("iannitram/demo", "Do the thing.")` is five lines: who, the task, how it files, `Write one brief per issue: ...`, `Add new issues to the queue in batches of at most 5 issues ...`, each ending in a newline.
2. The diff of `auto_roadmap_pass.rs` is only the expected string of that one assertion.
3. `auto_weekly_run.rs` passes unedited (it compares with `pm_brief(..)` itself).
4. Every `verify` command gives its expected result, and the `tools/ci.sh` part for what changed passes; the output is in the PR body.

Verify:
- `grep -q 'Write one brief per issue' crates/core/src/autopilot/passes.rs` (fail-before)
- `cargo test -p switchboard-core --test auto_roadmap_pass --test auto_weekly_run` (pass)
- `tools/ci.sh rust` (pass)

Roadmap node: `roadmap/nodes/planner-brief-rules.json` (wave 13 of `ROADMAP.md`, "Build waves"). Made on 2026-12-25 from the owner's ruling of that day, number 19 (enforce both), on the `unspecified:` gap `brief-per-issue`.

## Qwen brief
Expectation: the "Done when" list above, item by item.
Code map snippet:
```
`crates/core/src/autopilot/passes.rs` · present · The review, roadmap, merge and weekly passes, and the job starter behind them (AUTO-2 to AUTO-5): `after_poll_with`, `merge_pass`, `weekly_run_with`, `record_refused_merges`, `JobStarter`, `FleetStarter`.
```
