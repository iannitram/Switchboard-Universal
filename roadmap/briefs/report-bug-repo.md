What: The "Report a bug" button opens a new issue on a repo named `switchboard`, not on this project's repo. My ruling of 2026-12-25: reports open on this repo. In app/src/report-bug.ts change the one constant to `export const ISSUES_URL = "https://github.com/iannitram/Switchboard-Universal/issues/new";`. In app/src/report-bug.test.ts, the first test (`the URL targets the issue form with the bug label`): change the expected string to `https://github.com/iannitram/Switchboard-Universal/issues/new`. Edit the test first and see it fail. Nothing else in either file changes. Update the `docs/code-map.md` line of each source file you change (find it by file name; line numbers move; a line stays under 400 bytes) and keep the code map tests green.

Where (change only these):
- `app/src/report-bug.ts`
- `app/src/report-bug.test.ts`
- `docs/code-map.md`

Locked tests (must pass unedited, except where "What" names an edit):
- `app/src/report-bug.test.ts`

Size: Easy (Rust and, where a file under `app/` is listed, the face; any platform)

Done when:
1. `buildBugReportUrl("1.2.3", "Budget")` starts with `https://github.com/iannitram/Switchboard-Universal/issues/new?`.
2. `grep -rn 'iannitram/switchboard/' app/src` finds nothing.
3. The other tests of `report-bug.test.ts` pass unedited: the labels, the title and the body are as before.
4. Every `verify` command gives its expected result, and the `tools/ci.sh` part for what changed passes; the output is in the PR body.

Verify:
- `grep -q 'iannitram/Switchboard-Universal/issues/new' app/src/report-bug.ts` (fail-before)
- `cd app && npm test -- report-bug` (pass)
- `tools/ci.sh face` (pass)

Roadmap node: `roadmap/nodes/report-bug-repo.json` (wave 15 of `ROADMAP.md`, "Build waves"). Made on 2026-12-25 from the owner's ruling of that day, number 16 (bug reports open on this repo), on the `unspecified:` gap `report-bug-repo`.

## Qwen brief
Expectation: the "Done when" list above, item by item.
Code map snippet:
```
`app/src/report-bug.ts` · present · the Report bug button's action: a prefilled new issue holding only the app version and the open view (`reportBug`, `buildBugReportUrl`).
```
