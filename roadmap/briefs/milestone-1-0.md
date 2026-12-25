What: ROADMAP.md says the `1.0` milestone holds every issue of a `release: 1.0` feature, and the open issues of `feature: core` nodes carry no milestone. This is a task on GitHub; no file in the repo changes. (1) Read the `features:` block of ROADMAP.md and list the ids marked `release: 1.0`. (2) For each, list this repo's open issues with the label `feature:<id>` and no milestone: `gh issue list --state open --label feature:<id> --search 'no:milestone' --json number --limit 500`. (3) Set the milestone `1.0` on each one, through the create queue's own way of editing when the pipeline has one, else with `gh issue edit <n> --milestone 1.0`, at most 20 edits a minute. An issue of an `after-1.0` feature (the `runner` among them) is not touched, and no issue's milestone is changed from one value to another. (4) Put the list of issue numbers changed in the closing comment.

Where (change only these):
- (no file in the repo)

Locked tests (must pass unedited, except where "What" names an edit):
- (none)

Size: Easy (Rust and, where a file under `app/` is listed, the face; any platform)

Done when:
1. For every feature id marked `release: 1.0`, `gh issue list --state open --label feature:<id> --search 'no:milestone'` lists nothing.
2. No issue of an `after-1.0` or `after-2.0` feature changed its milestone.
3. `git status` shows no change in the repo.
4. The closing comment lists the issue numbers that got the milestone.
5. Every `verify` command gives its expected result, and the `tools/ci.sh` part for what changed passes; the output is in the PR body.

Verify:
- `test -z "$(gh issue list --state open --label feature:core --search 'no:milestone' --json number --jq '.[].number')"` (fail-before)

Roadmap node: `roadmap/nodes/milestone-1-0.json` (wave 17 of `ROADMAP.md`, "Build waves"). Made on 2026-12-25 from the `unspecified:` gap `milestone-1-0`; no ruling of the owner's was needed.

## Qwen brief
Expectation: the "Done when" list above, item by item.
Code map snippet:
```
(no code map line: this node changes no source file that has one)
```
