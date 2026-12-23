# Roadmap: Switchboard

Updated: 2026-12-23

features:
- core: The core and the fleet bridge, with the abilities index (release: 1.0)
- shell: App shell and packaging (release: 1.0)
- github: GitHub reads and writes (release: 1.0)
- budget: The budget panel (release: 1.0)
- sky: Constellation (release: 1.0)
- reports: Reports (release: 1.0)
- waiting: Waiting on you (release: 1.0)
- cli: The switchboard CLI (release: 1.0)
- mcp: switchboard mcp (release: 1.0)
- backup: Repo backup (release: 1.0)
- it: Loadout, fleet errors and IT tickets on this machine (release: 1.0)
- frontdoor: The front door chat (release: 1.0)
- autopilot: Project Manager, Budget Manager and satellite as code (release: 1.0)
- relay: A headless relay per machine, woken by a wake ping (release: after-1.0)
- loadouts: Every machine's loadout in routing (release: after-1.0)
- webhooks: One GitHub App with webhooks and a shared snapshot (release: after-1.0)
- chat-sync: Chats synced through fleet-state (release: after-1.0)
- local-only: Local only: Readiness, the prep loop and the work loop (release: after-1.0)
- platforms: Windows and Mac builds (release: after-1.0)
- fleet-rust: Porting fleet to Rust (release: after-1.0)
- dashboard: Retiring the fleet dashboard, only with my yes again (release: after-1.0)
- plugins: Plugins: add views, commands and MCP tools to Switchboard without changing the core (release: after-1.0)
- runner: The step runner: Switchboard runs a project's roadmap and its bug fixes from spec files (release: after-1.0)
- gamification: A gamification plugin (release: after-2.0)

## The features block

One line per feature: `- <id>: <title> (release: 1.0|after-1.0|after-2.0)`. An id is lowercase letters, digits and hyphens and never changes once issues carry it; it is the `feature:<id>` label. The block ends at the first line that does not start with `- `. The release marker is what SKY-2 and SKY-5 read: a `release: after-1.0` feature is drawn as a dark star on the outer ring but neither dims the constellation nor counts as drift. A `release: after-2.0` feature is drawn as a dark star on the outermost ring and, like after-1.0, is never counted and never drift. `Updated:` is the date this file was last brought in line with the code and the issues; re-date it on every edit. (The pipeline's block format is not ruled yet; this follows `SPEC.md` 2.10b and the pipeline's roadmap map. If the ruling changes the format, this block and `crates/core/src/sky/features.rs` change together.)

The regions, their Musts and their checks are in `SPEC.md`. Milestones: `1.0` holds every issue of a `release: 1.0` feature; `After 1.0` and `After 2.0` hold their dark stars once they get issues. Every issue carries exactly one `feature:<id>` label.

## Development stages

Each stage's first issues are `Blocked by` the stage before (written on the issues). Inside a stage, issues run in parallel unless an issue says otherwise.

| # | Stage | Features | Waypoint (SPEC.md) |
|---|---|---|---|
| 1 | **Core first.** Settings, the platform seams, the fleet bridge and its error record, the abilities index, the job log reader, the rules guard. The faces wait on this. | `core` | - |
| 2 | **The empty window**, once the core's settings are in: the Tauri window with five empty views, the error banner, the notice check, the AppImage. | `shell` | WP1 Shell up (with `switchboard budget`) |
| 3 | **GitHub.** The snapshot store, the transport, the GraphQL poll, the ETag skip, refresh-on-action, the create queue, the merge gate. Every view after it reads the snapshot. | `github` | - |
| 4 | **The read views**, in parallel: budget, sky, reports, waiting, with the CLI and the six MCP read tools beside them (the same core calls). | `budget`, `sky`, `reports`, `waiting`, `cli`, `mcp` | WP2 Read-only Switchboard |
| 5 | **Backup**, after `github`. | `backup` | WP3 Backups |
| 6 | **The loadout** (IT-1), then **the front door**, after `budget` (the router needs `fleet budget allow`) and the loadout. | `it` (IT-1), `frontdoor` | WP4 Front door |
| 7 | **Autopilot and the rest of IT**, after `github` and `frontdoor` (routed jobs use the router). | `autopilot`, `it` | WP5 Autopilot, WP6 Errors |
| 8 | **The design pass** (R04) on the running build, the last stage before 1.0: one shared design system across our apps; its findings are `design-pass` issues, each with the `feature:` label of the region whose view it changes (SKY-10). | all with a view | WP7 1.0 |

**Current state.** Stages 1 to 7 and the `runner` feature are merged; what is left before 1.0 is stage 8 (the design pass) and whatever is still open in the `1.0` milestone on GitHub, the open `core` work is laid out under "Build waves" below, and the history is in `CHANGELOG.md`.

After 1.0 the dark stars above get their own Specs and issues (the after-2.0 stars wait for 2.0); `platforms` turns the Mac and Windows seams on.

## The roadmap graph

The format, settled by `roadmap-graph`. One line per node: `- <id>: <title> (feature: <id>, type: build|research|prototype|grilling|task, size: easy|medium|hard, kind: <k>, after: <ids separated by spaces, or none>)`; `kind` is optional. A node is one unit of work; `after` lists the nodes that must be done first. Each node's detail is `roadmap/nodes/<id>.json`: `what`, `expectations`, `files_allowed`, `test_files`, `verify`, `code_map_entries`, and `issue` once the node has its issue (a `grilling` node also has `question`). An issue is made from a node, never the other way round; the issue carries the label `node:<id>`. `unspecified:` holds what is known to be missing: `- <id>: <gist> (waits on: <ids>)`. `switchboard roadmap lint <clone>` checks the graph and names each problem by id: ids are unique and lowercase, every `after` and `waits on` id is a node, no dependency cycle, every node has its spec file, a build node has `verify`, `files_allowed`, `test_files` and `code_map_entries`, and each node's feature is in the features block. A feature with no node is a warning. The workflows that run this graph are in `specs/`.

nodes:
- runner-spec: Spec files load and validate (feature: runner, type: build, size: medium, kind: data-shape, after: none)
- runner-engine: The step engine: run one step and move the state (feature: runner, type: build, size: hard, kind: state, after: runner-spec)
- runner-waiting: Owner steps raise one Waiting on you item (feature: runner, type: build, size: medium, kind: state, after: runner-engine)
- roadmap-graph: Read the roadmap graph and lint it (feature: runner, type: build, size: medium, kind: data-shape, after: runner-spec)
- roadmap-units: Turn nodes into issues and link them in order (feature: runner, type: build, size: medium, kind: wiring, after: roadmap-graph)
- roadmap-drift: Compute drift between the roadmap and the issues (feature: runner, type: build, size: easy, kind: pure-fn, after: roadmap-graph)
- fleet-state-write: Can Switchboard write fleet-state files safely? (feature: runner, type: research, size: easy, after: none)
- unit-frontier: List ready work and choose the next unit (feature: runner, type: build, size: medium, kind: pure-fn, after: roadmap-units)
- unit-claim: Claim a unit with a lock two workers cannot share (feature: runner, type: build, size: hard, kind: state, after: unit-frontier fleet-state-write)
- unit-job: Write the build job from the node file (feature: runner, type: build, size: medium, kind: data-shape, after: unit-claim)
- unit-proof: Prove a test is red and the code map matches the change (feature: runner, type: build, size: medium, kind: pure-fn, after: roadmap-graph)
- unit-land: Open the pull request and record the result (feature: runner, type: build, size: medium, kind: wiring, after: unit-job unit-proof)
- roadmap-run-live: roadmap-run builds one project end to end (feature: runner, type: build, size: hard, kind: wiring, after: runner-waiting roadmap-drift unit-land)
- bug-intake: Collect a bug report into one tracked bug (feature: runner, type: build, size: hard, kind: data-shape, after: runner-engine fleet-state-write)
- bug-fix: Reproduce, fix and record one bug (feature: runner, type: build, size: hard, kind: state, after: bug-intake unit-claim unit-proof)
- bug-sweep: Check sister apps for the same bug (feature: runner, type: build, size: medium, kind: wiring, after: bug-fix)
- bug-loop-live: bug-loop fixes one reported bug end to end (feature: runner, type: build, size: hard, kind: wiring, after: runner-waiting bug-sweep unit-land)
- run-scoring: Score a sample of runs and propose changes to the specs (feature: runner, type: build, size: hard, kind: state, after: roadmap-run-live)
- sky-roadmap-graph: The Roadmap lens draws the node graph (feature: runner, type: build, size: medium, kind: ui, after: roadmap-graph)
- map-test-core: Structural code map tests for the core and CLI trees replace the tests that pin its wording (feature: core, type: build, size: medium, kind: docs, after: none)
- map-test-tauri: A structural code map test replaces the Tauri tests that pin its wording (feature: core, type: build, size: medium, kind: docs, after: none)
- map-test-face: A structural code map test replaces the React face tests that pin its wording (feature: core, type: build, size: medium, kind: docs, after: none)
- spec-musts: Shorten the long Musts in SPEC.md, take issue numbers out, mark the learned pick planned (feature: core, type: task, size: medium, kind: docs, after: none)
- glossary-runner: GLOSSARY gains a Runner section defining Node, Unit, Spec and Run (feature: core, type: task, size: easy, kind: docs, after: none)
- shell-scenes: Named scenes for the face, rendered in vitest and to PNG for the design pass (feature: shell, type: build, size: medium, kind: ui, after: none)
- spec-fold: SPEC.md loses Review dispositions and tells prior art and the platform plan once (feature: core, type: task, size: medium, kind: docs, after: spec-musts)
- map-core: Code map header, Layout and core sections, one line per file (feature: core, type: task, size: medium, kind: docs, after: map-test-core map-test-face)
- map-github: Code map github sections, one line per file (feature: core, type: task, size: easy, kind: docs, after: map-core)
- map-sky-core: Code map core sky sections, one line per file (feature: core, type: task, size: easy, kind: docs, after: map-github)
- map-sky-face: Code map Sky face sections, one line per file (feature: core, type: task, size: medium, kind: docs, after: map-sky-core)
- map-waiting-reports: Code map bug, waiting and reports sections, one line per file (feature: core, type: task, size: medium, kind: docs, after: map-sky-face)
- map-budget: Code map budget section, one line per file (feature: core, type: task, size: easy, kind: docs, after: map-waiting-reports)
- map-backup: Code map backup section, one line per file (feature: core, type: task, size: medium, kind: docs, after: map-budget)
- map-frontdoor: Code map frontdoor section, one line per file (feature: core, type: task, size: hard, kind: docs, after: map-backup)
- map-autopilot: Code map autopilot section, one line per file (feature: core, type: task, size: medium, kind: docs, after: map-frontdoor)
- map-runner: Code map runner, roadmap, unit and workloop sections, one line per file, and the status paragraph (feature: core, type: task, size: hard, kind: docs, after: map-autopilot)
- map-it: Code map it section, one line for it.rs (feature: core, type: task, size: easy, kind: docs, after: map-runner map-test-tauri)
- map-cli-mcp: Code map cli and mcp sections, one line per file (feature: core, type: task, size: medium, kind: docs, after: map-it)
- map-shell-face: Code map Tauri shell and React face, one line per file (feature: core, type: task, size: medium, kind: docs, after: map-cli-mcp)
- map-guards: Turn on the code map size guard, the no-issue-number guard and the every-file check (feature: core, type: build, size: medium, kind: wiring, after: map-shell-face)
- state-file: The state-file module, with LocalItems and RunnerItems moved onto it (feature: core, type: build, size: medium, kind: state, after: map-guards)
- state-file-held: HeldRecords on the state-file module (feature: core, type: build, size: easy, kind: state, after: state-file)
- state-file-marks: Marks on the state-file module, keeping delete-when-empty (feature: core, type: build, size: easy, kind: state, after: state-file)
- state-file-backup: The backup manifest through the state-file module (feature: core, type: build, size: easy, kind: state, after: state-file)
- state-file-settings: The settings file through the state-file module (feature: core, type: build, size: easy, kind: state, after: state-file)
- state-file-runner: The runner's StateStore on the state-file module (feature: core, type: build, size: easy, kind: state, after: state-file)
- state-file-snapshot: SnapshotStore on the state-file module (feature: core, type: build, size: easy, kind: state, after: state-file)
- state-file-autopilot: AutopilotState on the state-file module (feature: core, type: build, size: easy, kind: state, after: state-file)
- guarded-core: One guarded-write module in core (feature: core, type: build, size: hard, kind: wiring, after: state-file)
- guarded-cli: The CLI's guarded writes on the core module, trait Writes deleted (feature: core, type: build, size: medium, kind: wiring, after: guarded-core)
- guarded-mcp: MCP's guarded writes on the core module, the drift fixed, trait WriteCore shrunk (feature: core, type: build, size: hard, kind: wiring, after: guarded-cli)
- read-waiting: One core read model for Waiting on you, with warnings, for the window, the CLI and MCP (feature: core, type: build, size: medium, kind: wiring, after: guarded-mcp)
- read-sky: One core read model for the Sky, with warnings, for the window, the CLI and MCP (feature: core, type: build, size: medium, kind: wiring, after: read-waiting)
- read-constellation: One core read model for a Constellation, with warnings, for MCP (feature: core, type: build, size: easy, kind: wiring, after: read-sky)
- read-star: One core read model for a Star's facts, with warnings, for the CLI and MCP (feature: core, type: build, size: medium, kind: wiring, after: read-constellation)
- read-reports: One core read model for Reports, naming the chat threads left out (feature: core, type: build, size: medium, kind: wiring, after: read-star)
- read-budget: One core read model for the Budget view, with warnings, for the window, the CLI and MCP (feature: core, type: build, size: medium, kind: wiring, after: read-reports)
- read-errors: One core read model for Fleet errors and open IT tickets, with warnings, for the window, the CLI and MCP (feature: core, type: build, size: medium, kind: wiring, after: read-budget)
- line-file-stores: Decide whether the line-file stores share one module (feature: core, type: grilling, size: medium, kind: state, after: state-file)
- state-file-locks: Decide whether the five unlocked state files need the file lock (feature: core, type: grilling, size: medium, kind: state, after: state-file-snapshot spec-musts)
- learned-pick: Wire the learned pick into routing, or rule it out (feature: core, type: grilling, size: medium, kind: wiring, after: spec-musts map-frontdoor)
- review-verdict-head: The verdict reader accepts the head sha the review brief asks for (feature: autopilot, type: build, size: easy, kind: pure-fn, after: none)
- budget-timer-claude: The budget timer's push keeps Claude's reading and estimate (feature: budget, type: build, size: easy, kind: wiring, after: none)
- weekly-backup-waiting: The weekly backup records its result in Waiting on you (feature: backup, type: build, size: medium, kind: wiring, after: none)
- write-refresh: Archive and restore re-read the repo right after the write (feature: github, type: build, size: medium, kind: wiring, after: none)
- poll-paging: The poll pages past the 100 newest issues (feature: github, type: build, size: medium, kind: wiring, after: none)
- waiting-age-refresh: Waiting on you shows the snapshot's age and has Refresh (feature: waiting, type: build, size: easy, kind: ui, after: none)
- waiting-carry: A snapshot item keeps the time it was first seen (feature: waiting, type: build, size: easy, kind: wiring, after: none)
- waiting-actions: Every Waiting on you item's one action does something (feature: waiting, type: build, size: easy, kind: ui, after: none)
- waiting-handoffs-it: Unopened Claude handoffs and IT tickets that need a setting show in Waiting on you (feature: waiting, type: build, size: medium, kind: wiring, after: waiting-carry)
- queued-asks-list: A face lists the held asks (feature: frontdoor, type: build, size: easy, kind: wiring, after: none)
- runner-waiting-load: Runner owner steps show in Waiting on you (feature: runner, type: build, size: medium, kind: wiring, after: waiting-carry)
- spec-truth: SPEC.md says what the build does where the two have drifted (feature: core, type: task, size: medium, kind: docs, after: spec-fold)

unspecified:
- approval-lines: Who writes the dated approval line into SPEC.md and ROADMAP.md after you answer (waits on: runner-waiting)
- picked-lane: Whether `fleet run` honours a lane `fleet pick` already chose, or picks again (waits on: unit-job)
- fleet-pick-exits: `fleet pick` answers with exits 3, 4 and 5; the runner reads only 0 and 75 today (waits on: runner-engine)
- design-pass: The stage 8 design pass findings, filed as `design-pass` issues once the scenes render (waits on: shell-scenes)
- craft-atomic: Write state files through craft-atomic instead of a second copy; held by the Rust version decision and the save-relay import (waits on: state-file)
- budget-after-1-0: Shared quota, fallback before output, the MCP reply budget, setup and doctor: one issue that needs splitting into four nodes (waits on: none)
- sky-after-1-0: The project prompt panel, stage to celestial body, and priority as distance from the centre have issues but no Spec yet (waits on: none)
- review-ladder: AUTO-3's fixer tries and the step up to the next size: only the first review is ever started and `autopilot::review::step` has no caller; build it or mark it planned (waits on: review-verdict-head)
- runner-faces: No face runs `specs/roadmap-run.json` or `specs/bug-loop.json` yet: the commands the specs mark `exists: false`, and the git and GitHub adapters behind them (waits on: runner-waiting-load)
- caldav-reader: WAIT-2's CalDAV reader has a trait and no implementation; it needs my yes for a stored credential, U7 (waits on: none)
- it-ladder-bug: IT-4 and SKY-10: `it::ladder_out_bug` and `sky::labels::bug_label` have no caller; nothing records that a card ran out of ladder, so the rule for it is my call (waits on: none)
- it-triage: IT-3's `triage_job` has no caller and nothing reads `never_on`, U9 (waits on: none)
- instruction-files: AUTO-7 and AUTO-8: `instructions::place` and `drifted` have no caller; whether the core or the pipeline handles the worktree is my call, U6 (waits on: none)
- open-in-claude: FD-8 says a handoff starts a desktop session seeded with the packet; the button copies the prompt; build the opener or change the Must (waits on: none)
- priority-source: SKY-9 reads `priority.json` in the app data folder and nothing writes it there, so a fresh install polls no repo, U4 (waits on: none)
- appimage-cli: The Spec says the AppImage bundles the `switchboard` binary; the bundle holds only the app (waits on: none)

## Build waves

A wave is a set of nodes handed out together. Every node in a wave has its `after` nodes done, or in the same wave and built before it. A node is done when its issue is closed, and a wave is done when all its nodes are. **The next wave is the first one in this table with a node that is not done.** Wave 7 changes files that waves 3 to 5 also change (`waiting.rs`, `confirm.rs`, `cli.rs`, `commands.rs`, `Waiting.tsx`), so it waits its turn; `review-verdict-head` alone touches none of them and may be taken at any time. Wave 7 is what stands between the build and the Spec's waypoints WP2 to WP6. The nodes in the `nodes:` block above that are in no wave are done.

| Wave | What it is | Nodes, in build order | Inside the wave |
|---|---|---|---|
| 1 | The tests that pin code map wording give way to structural tests; the document prep | `map-test-core`, `map-test-tauri`, `map-test-face`, `spec-musts`, `glossary-runner`, `shell-scenes` | in parallel; no two change the same file |
| 2 | The code map revision: one line per source file, then the guards that keep it so | `map-core`, `map-github`, `map-sky-core`, `map-sky-face`, `map-waiting-reports`, `map-budget`, `map-backup`, `map-frontdoor`, `map-autopilot`, `map-runner`, `map-it`, `map-cli-mcp`, `map-shell-face`, `map-guards`; beside them `spec-fold` | one at a time in this order (each edits `docs/code-map.md`); `spec-fold` in parallel |
| 3 | The state-file module: one way to read, change and write a JSON state file | `state-file`, then `state-file-held`, `state-file-marks`, `state-file-backup`, `state-file-settings`, `state-file-runner`, `state-file-snapshot`, `state-file-autopilot` | `state-file` first; the seven moves in parallel, each adding its own code map line |
| 4 | Guarded writes: the rules guard and the write behind it in one core module, for both faces | `guarded-core`, `guarded-cli`, `guarded-mcp` | one at a time in this order |
| 5 | Read models: one core answer per view, with warnings, for the window, the CLI and MCP | `read-waiting`, `read-sky`, `read-constellation`, `read-star`, `read-reports`, `read-budget`, `read-errors` | one at a time in this order (each edits `crates/core/src/read/mod.rs`) |
| 6 | Three questions for me; each is built only after my answer | `line-file-stores`, `state-file-locks`, `learned-pick` | each raises one Waiting on you item; in parallel once answered |
| 7 | The 1.0 leftovers: Musts whose code is written and tested but that no face calls (found by the 2026-12-23 Spec check) | `review-verdict-head`, `budget-timer-claude`, `weekly-backup-waiting`, `write-refresh`, `poll-paging`, `waiting-age-refresh`, `waiting-carry`, `waiting-actions`, `queued-asks-list`, then `waiting-handoffs-it`, `runner-waiting-load`; beside them `spec-truth` | in parallel, except that the nodes changing `crates/core/src/waiting.rs` or `app/src/views/Waiting.tsx` go one at a time; these nodes get their issues from this file (`roadmap-units`) before the wave starts |

How to build one node (the same for a person, a paid model and a local model):

1. Open `roadmap/nodes/<id>.json`. `what` says what changes and in what order; `expectations` is the list the reviewer checks; `issue` is the issue number, and the issue body is the full brief (`AGENTS.md`, rule 2): it holds the exact text to paste and the line numbers, which the node file only summarises. `roadmap/briefs/<id>.md` is a copy of that body for a builder with no way to read GitHub; where the two differ the issue is right. A node with no `issue` yet is built from its node file alone.
2. Change only the files in `files_allowed`. A file in `test_files` that already exists is a locked test: it must pass unchanged unless `what` says to edit it.
3. Run every command in `verify` from the repo root. One marked `fail-before` must fail before the change and pass after it; one marked `pass` must pass after it. Then run the `tools/ci.sh` part for what you touched (`rust`, `app`, `face` or `lint`).
4. A node that adds, moves or deletes a source file changes that file's line in `docs/code-map.md` in the same pull request (`code_map_entries` names the files).
5. Open the pull request with `Closes #<issue>` and the verify output in its body (`AGENTS.md`, rules 4 and 5).

Sizes say who builds: an `easy` node is written so the local lane can do it from the node file and the issue's "Qwen brief"; `medium` and `hard` go to a paid lane; a failed job moves the issue up one size (`AGENTS.md`, rule 6). A `grilling` node is never built before its `question` is answered. `task` nodes change documents only.

## Code map and skeleton

`docs/code-map.md` holds the modules, what each owns, how they interlink and each one's status. All 1.0 core modules (`crates/core`), CLI/MCP commands (`crates/cli`), Tauri commands (`app/src-tauri`), and React views (`app/`) are present with no `todo!` stubs remaining, alongside a stub `fleet.py` for core tests (`crates/core/tests/fixtures/fleet-stub/`) and CI on Linux, Mac and Windows.

Build and test: `tools/ci.sh` runs the Rust format, lint and tests, the face checks, Python tests, notice check and architecture lints; `tools/ci.sh rust|app|face|lint` runs one part. The Tauri app and the AppImage build with `cargo build -p switchboard-app` / `npm run tauri build` in `app/`. Rust and Tauri are compiled only inside the build container on the Strix Halo computer, never on the host.

## Open source brought in

From the Prior art list in `SPEC.md` (awaiting my approval, R41). Code comes in only where the license allows it, with credit; otherwise ideas only.

| Project | License | What we take | Where it lands |
|---|---|---|---|
| BroCrew (our archived fork, upstream `brocrew/brocrew`) | Apache-2.0 | Code: the plain TypeScript chat parts (message paths, links, receipts, composer notices) lifted as is; the Vue composer, messages, Waiting on you item and work report entry ported to React (U2) | `app/src/brocrew/`, each file with its notice (SHELL-2) |
| rengwu/wayfinder-maps | MIT | The look of the sky; the renderer is ours | `sky` face, credited in the README |
| ocuclaw/obsidian-wayfinder | MIT | Ideas: dependency layers and the takeable frontier | `sky` (SKY-3, SKY-7) |
| ccusage/ccusage | MIT | Ideas: reading Claude Code's local usage logs; code adopted with credit (`NOTICE`): the list of Claude configuration folders | BUD-4's estimate |
| josegonzalez/python-github-backup | MIT | Ideas: what a full repo backup covers | `backup` (BAK-1) |
| musistudio/claude-code-router, BerriAI/litellm, lm-sys/RouteLLM | MIT, MIT, Apache-2.0 | Ideas: rule routing, fallbacks and cost tracking, cost-quality trade | `frontdoor` router and adapters |
| BloopAI/vibe-kanban, mvschwarz/openrig | Apache-2.0 | Ideas: a board of agent work per worktree; one map of agent roles | `reports`, `autopilot` |
| winfunc/opcode, smtg-ai/claude-squad | AGPL-3.0 | Ideas only | - |

The Rust crates the issues may add: `tauri` 2 (the shell), `serde`/`serde_json` (already in), an HTTP client for the transport and the adapters, a clock-free cron check (AUTO-5 is written by hand against the injected clock). Each new crate is named in its PR.

## Platforms (R04)

1.0 ships one AppImage for Linux (SteamOS on the Strix Halo computer, Desktop Mode; Game Mode is U1). Mac and Windows are kept honest from day one: CI builds and tests the core and the CLI on all three, and every OS difference sits in `crates/core/src/platform.rs` (the Python launcher, the dev root, the NextCloud folder, the keychain, the loadout probe list, the bundle). The `platforms` feature (After 1.0) fills in the Mac and Windows seams and adds the dmg and nsis bundles. An issue that is specific to one OS carries a `platform:` label.

## Unknowns that hold issues

| Unknown | Holds | Until then |
|---|---|---|
| U2 BroCrew lift or port | the ported React components | lift plain TypeScript, port Vue components |
| U4 priority source | SKY-9 | the copy in fleet-state |
| U5 who lands pool edits | BUD-2 | local edit plus a Waiting on you item |
| U6 per-CLI instruction files | AUTO-7 | instructions in the prompt for a CLI with no untracked option |
| U7 NextCloud and CalDAV on this machine | BAK-1, WAIT-2 (needs my yes for a stored credential) | the rest of 1.0 goes on |
| U8 the labeller model | FD-2's small model | rules only |
| U9 the pipeline batch's extra fields, `never_on`, `it-triage` | CORE-4's extra fields, IT-3 | "not recorded"; no `it-triage` job |
| U13 the vault agent scripts | FD-1's trigger words | Harmon and the Therapist built in |
