# shell: named scenes for the face, rendered in vitest and to PNG for the design pass

Node `shell-scenes`. This is the body of issue 492, copied on 2026-12-23; if the two differ, the issue is right.

What: named fixture states of the face (for example `budget-braked`, `sky-with-drift`, `waiting-empty`), each a view plus the core answers it needs. They seed the face through Tauri's `mockIPC`, and two things use them: vitest, and a Playwright runner against the Vite dev server that writes one PNG per scene per size. The design pass (R04) is where agents most need to see the app; with this a satellite can attach before and after images to its PR. Adopted by owner ruling, 2026-11-16 (pick 4 of the potn-dev proposal "Switchboard: lessons from Craft Anything's agent workflow").

Where: new `app/src/scenes.ts` (the scenes) and `app/scripts/scenes.mjs` (the runner); `app/package.json` (a `scenes` script, a pinned `playwright` devDependency); `app/src/dev-fixtures.ts`, `app/src/dev-core.ts`, `app/vite.config.ts` (the existing fixture mode); one vitest file; `docs/code-map.md`. Code map: [Layout](../blob/main/docs/code-map.md#layout) (`app/`).

Size: Medium (about 200-300 changed lines over 5-6 files; two toolchains, npm/Vite and Playwright with its browser; no platform, but Playwright downloads a browser on whichever machine runs it).

Blocked by: none.

Order: before the stage 8 design pass (ROADMAP "Development stages", row 8; SPEC.md WP7). The design-pass issues should be `Blocked by` this one. I could not confirm a design-pass issue number: `gh` was not logged in where this was written, and ROADMAP shows stage 8 not started. The Project Manager adds this issue to the first design-pass issue's `Blocked by` when it is filed.

## What exists today (checked on origin/main)

The face already has one unnamed fixture state. `VITE_FIXTURE=1` in a git-ignored `.env.development.local` makes `vite.config.ts` alias `@tauri-apps/api/core` to `app/src/dev-core.ts`, which answers commands from `app/src/dev-fixtures.ts` (`fixtureAnswer`). `VITE_VIEW=<view>` opens a view first (`App.tsx:18-20`). The proposal doesn't mention this. Build the scenes on it, or replace it, but don't keep two fixture systems: `dev-fixtures.ts`'s data becomes a `populated` scene. The face tests mock `../core`'s `call` with `vi.fn()`. Scenes use `mockIPC` from `@tauri-apps/api/mocks` (in the pinned `@tauri-apps/api` 2.1.1) because the same seeding works in jsdom and in a real browser page.

## Done when

1. `app/src/scenes.ts` exports at least `budget-braked`, `sky-with-drift`, `waiting-empty` and `populated` (the current dev fixtures), each `{ view, answers: { <command>: <answer> } }`, plus `seedScene(name)`, which calls `mockIPC` to answer from `answers`. A command a scene doesn't answer rejects, with an error naming the scene and the command.
2. A vitest test renders each scene's view under `seedScene` and finds one scene-specific text (for example, `budget-braked` shows the brake notice).
3. `npm run scenes -- --only budget-braked` starts the Vite dev server in scene mode, opens the scene in Playwright's Chromium at each size (at least 1280x800 and 800x1280), and writes `app/scenes-out/budget-braked-1280x800.png` and `app/scenes-out/budget-braked-800x1280.png`. Without `--only` it writes every scene. `app/scenes-out/` is git-ignored.
4. Scene mode is dev-only: `npm run build` output contains no scene data (as for `VITE_FIXTURE` today).
5. `reference/design-pass.md` in the pipeline is not edited here. The PR body shows one scene's PNGs and says how a satellite attaches before and after images.
6. `npm ci && npm run build && npm test` pass in `app/`; the tails go in `Tests and lint:` (R40). Say which machine ran the Playwright step.

Not in this issue: a reference-image diff. Upstream stops at PNGs; add a diff only once the images prove stable from run to run.

The 2026-11-07 concern about Tauri and WebKit doesn't apply: the runner drives the Vite dev server in Chromium, not the Tauri window.

## Upstream (reuse with attribution)

`storytold/craft-anything` at `2e7f276`, MIT OR Apache-2.0: code may be reused with attribution in the file and the PR (theirs is Rust/egui, so this is mostly the idea).
- The scenes and the `headless` flag: `crates/ui-egui/src/demo.rs`.
- About 40 scenes rendered to PNG: `crates/ui-egui/examples/snapshot.rs`.

Filed from potn-dev #233 (`proposals/switchboard-craft-anything-lessons.md`), adopted by owner ruling on 2026-11-16 ("Merge + file issues (Recommended)").
