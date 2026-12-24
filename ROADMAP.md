# Roadmap: Switchboard

Updated: 2026-12-24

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

One line per feature: `- <id>: <title> (release: 1.0|after-1.0|after-2.0)`. An id is lowercase letters, digits and hyphens and never changes once issues carry it; it is the `feature:<id>` label. The block ends at the first line that does not start with `- `. The release marker is what SKY-2 and SKY-5 read: a `release: after-1.0` feature is drawn as a dark star on the outer ring but neither dims the constellation nor counts as drift. A `release: after-2.0` feature is drawn as a dark star on the outermost ring and, like after-1.0, is never counted and never drift. `Updated:` is the date this file was last brought in line with the code and the issues; re-date it on every edit. (The pipeline's block format is not ruled yet; this follows `SPEC.md` (SKY-2, SKY-3 and SKY-5) and the pipeline's roadmap map. If the ruling changes the format, this block and `crates/core/src/sky/features.rs` change together.)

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
- summary-budget: `rewrite_summary` in `frontdoor/answer.rs` calls the outgoing model with no budget check, so a braked pool is still spent on a handoff summary; AUTO-1 and FD-3 (waits on: none)
- untallied-calls: The handoff summary call and the paid labeller call log no tokens and no cost, so FD-11's numbers miss them (waits on: none)
- prose-done-when: `BasicChecks` reads a `done_when` written as prose as unmet, so the `check-release` step of `specs/bug-loop.json` cannot pass in a live run (waits on: none)
- stale-mentions: Comments that name things now gone: `dev-core.ts` in `tools/arch_lint.py`, `tools/test_arch_lint.py`, `crates/core/src/parity.rs` and `crates/core/tests/face_parity.rs`; "Skeleton only" in `crates/core/src/lib.rs`; and `settings::temp_path`, which only a test still calls (waits on: none)
- view-list: Comments in `app/src-tauri/src/main.rs` and `app/src/App.tsx` say five views and `views()` leaves out Loadout; the face shows Loadout and Settings too (waits on: none)
- report-bug-repo: `app/src/report-bug.ts` opens bug reports on the `switchboard` repo, not on this one; which repo they belong on is my call (waits on: none)
- held-restore-check: The held new-repo pass of a restore writes without the full manifest check the first pass makes; decide whether it repeats the check (waits on: none)
- milestone-1-0: The open issues for `feature: core` nodes carry no `1.0` milestone though the feature is release 1.0 (waits on: none)
- brief-per-issue: AUTO-2 says one brief per issue and GH-4 says staggered batches; `pm_brief` and `ROADMAP_TASK` in `autopilot/passes.rs` ask for neither, and `unit/job.rs` and `roadmap/units.rs::plan` have no caller (waits on: none)
- bare-ledger-id: A ledger id with no owner (`good#2`) when two owners have that repo marks the job on the first owner by name, in the Sky, the Constellation and now the Star; whether to mark both or neither is my call (waits on: none)
- lost-warnings: With only snapshot files that do not read, the Sky view says "no snapshot yet" and shows no "Left out" line, because a refusal carries no warnings (waits on: none)
- banner-warnings: The "Left out" line above the error banner repeats a snapshot warning that the Sky and Waiting on you already show, has no style of its own, and makes each view change read every snapshot; decide what it shows (waits on: none)
- stale-pass: A PASS verdict that names an older commit than the PR's head is not merged, not reviewed again and raises no Waiting on you item; and the review brief does not yet tell the reviewer to name the head sha in the verdict line (waits on: none)
- write-refresh-window: After a confirmed archive or restore the core re-reads the repo, but the window emits no `snapshot` event and the re-read does not take the lock the poll takes, so the Sky shows the new state only at the next poll and an older poll can overwrite it; queued creates, review comments and labels are followed by no re-read (waits on: none)
- partial-snapshot: A repo read stops at 1000 issues, 100 labels, 50 milestones and 50 PRs and nothing marks the snapshot as partial; GH-1 does not state the caps (waits on: none)
- seen-cli-refresh: The CLI's `refresh` and the re-read after a merge do not record first-seen times, so where the window never runs a Waiting on you item's time still moves at each read; and the CLI and MCP `waiting` do not print the snapshot's age the core answer holds (waits on: none)
- handoff-items: A handoff's Waiting on you item shows the first line of the ask to every role, leaves only when opened in the window, and one that could not be listed is reported on stderr only; decide the item's text, an age limit or a drop command, and where the failure shows (waits on: none)
- it-ticket-repo: An IT ticket item's source holds the issue number without the repo; first-seen times are kept apart by link, but the source should name the repo (waits on: none)
- backup-record-error: When a weekly backup is written but its Waiting on you record cannot be, the weekly report shows that repo as an error and does not say the backup was written (waits on: none)
- lint-feature-node: `specs/roadmap-run.json` promises that a feature without a node fails the roadmap lint, and the lint only warns; make it an error or reword the check (waits on: none)

## Build waves

A wave is a set of nodes handed out together. Every node in a wave has its `after` nodes done, or in the same wave and built before it. A node is done when its issue is closed, and a wave is done when all its nodes are. **The next wave is the first one in this table with a node that is not done.** Waves 1 to 5 and wave 7 are built; wave 6 waits on the owner's three answers. The nodes in the `nodes:` block above that are in no wave are done.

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

What we take from each peer is in `PEERS.md`.

The Rust crates the issues may add: `tauri` 2 (the shell), `serde`/`serde_json` (already in), an HTTP client for the transport and the adapters, a clock-free cron check (AUTO-5 is written by hand against the injected clock). Each new crate is named in its PR.

## Platforms (R04)

The platform plan is in `docs/code-map.md`, Platforms. An issue that is specific to one OS carries a `platform:` label.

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
