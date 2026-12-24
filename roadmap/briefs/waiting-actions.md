What: WAIT-1: each item has one action. In app/src/views/Waiting.tsx the action button calls `ask`, which returns early for every item that is not an archive or restore request, so the other buttons do nothing. Keep the confirm step for guarded requests. For any other item whose `link` is `http://` or `https://`, open it in the system browser the way app/src/report-bug.ts does (`openUrl` from `@tauri-apps/plugin-opener` inside Tauri, `window.open` otherwise). For any other link (a backup folder, the priority file, `handoff:...`), copy the link to the clipboard and show a `role="status"` line `Copied: <link>`; if the clipboard is missing or refuses, the line is the link itself. No new command and no new permission. Update the `docs/code-map.md` line of each source file you change (find it by file name; line numbers move) and keep the code map tests green.

Where (change only these):
- `app/src/views/Waiting.tsx`
- `app/src/views/WaitingActions.test.tsx`
- `docs/code-map.md`

Locked tests (must pass unedited):
- `app/src/views/Waiting.test.tsx`
- `app/src/views/WaitingConfirm.test.tsx`

Size: Easy (Rust and, where a file under `app/` is listed, the face; any platform)

Done when:
1. Pressing `Open issue` or `Open PR` opens exactly that item's link once and shows no confirm step.
2. Pressing `Open the backup folder` copies the folder path and shows `Copied: <path>`.
3. Pressing `Confirm in the app` still opens the confirm step and opens or copies nothing.
4. `Waiting.test.tsx` and `WaitingConfirm.test.tsx` pass unedited.
5. Every `verify` command gives its expected result, and the `tools/ci.sh` part for what changed passes; the output is in the PR body.

Verify:
- `cd app && npm test -- WaitingActions` (fail-before)
- `tools/ci.sh face` (pass)

Roadmap node: `roadmap/nodes/waiting-actions.json` (wave 7 of `ROADMAP.md`, "Build waves"). Found by the 2026-12-23 Spec check: the Must's code is written and tested but no face calls it, or the two sides disagree.

## Qwen brief
Expectation: the "Done when" list above, item by item.
Code map snippet:
```
`app/src/views/Waiting.tsx` · present · WAIT-1, CORE-3: the Waiting on you view (`Waiting`, `WaitingList`) and the confirm or drop step of a guarded request (`guardedRequest`, `shownItem`).
```
