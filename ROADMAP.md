# Roadmap: Switchboard

Updated: 2026-12-25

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

**Current state.** Stages 1 to 7 and the `runner` feature are merged; what is left before 1.0 is stage 8 (the design pass) and whatever is still open in the `1.0` milestone on GitHub, the open work is laid out under "Build waves" below (no face starts a runner before 1.0: my ruling of 2026-12-25), and the history is in `CHANGELOG.md`.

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
- line-file-stores: One line-file module, with the chat thread store on it (feature: core, type: build, size: medium, kind: state, after: state-file)
- line-file-bugs: The bug ledger reads and rewrites through the line-file module (feature: core, type: build, size: easy, kind: state, after: line-file-stores)
- line-file-pool-edits: The pool edit ledger appends through the line-file module (feature: core, type: build, size: easy, kind: state, after: line-file-stores)
- state-file-locks: The snapshot store changes and saves under its file's lock (feature: core, type: build, size: medium, kind: state, after: state-file-snapshot spec-musts)
- snapshot-change-sites: The poll and `refresh` set the read time and the ETag on the snapshot that is in the file (feature: github, type: build, size: medium, kind: wiring, after: state-file-locks)
- learned-pick: The router can pick by the learned rule when it is given job rows (feature: core, type: build, size: medium, kind: pure-fn, after: spec-musts map-frontdoor)
- learned-pick-ask: An ask routes with the rows of the ledger and the chat threads (feature: frontdoor, type: build, size: medium, kind: wiring, after: learned-pick)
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
- window-write-event: The window sends `snapshot` after a confirmed archive or restore and after a merge pass (feature: github, type: build, size: medium, kind: wiring, after: none)
- seen-refresh-cli: The CLI's `refresh` records first-seen times (feature: waiting, type: build, size: easy, kind: wiring, after: none)
- seen-after-merge: The re-read after a merge records first-seen times (feature: waiting, type: build, size: medium, kind: wiring, after: none)
- waiting-age-cli: `switchboard waiting` says the snapshot's age (feature: cli, type: build, size: easy, kind: wiring, after: seen-refresh-cli)
- waiting-age-mcp: The MCP `waiting` tool says the snapshot's age (feature: mcp, type: build, size: medium, kind: wiring, after: none)
- snapshot-partial: A read that stops at a cap marks the snapshot partial, and GH-1 states the caps (feature: github, type: build, size: medium, kind: data-shape, after: seen-after-merge)
- partial-warnings: Every read model warns of a partial snapshot, naming the repo and the cap (feature: github, type: build, size: easy, kind: wiring, after: snapshot-partial)
- sky-lost-warnings: The Sky's `no snapshot yet` still names the files left out (feature: sky, type: build, size: medium, kind: ui, after: window-write-event)
- summary-budget: The handoff summary call asks the budget gate first (feature: frontdoor, type: build, size: medium, kind: wiring, after: none)
- summary-tally: The handoff summary call's tokens and cost are logged on the thread (feature: frontdoor, type: build, size: medium, kind: state, after: summary-budget)
- it-ticket-repo: An IT ticket item's source names the repo (feature: waiting, type: build, size: easy, kind: data-shape, after: none)
- backup-record-error: A weekly backup whose Waiting on you record fails still says what the backup did (feature: backup, type: build, size: easy, kind: wiring, after: none)
- stale-mentions: No code or comment makes room for the gone `dev-core.ts`, and the core is not called a skeleton (feature: core, type: build, size: easy, kind: docs, after: none)
- settings-temp-path: `settings::temp_path`, which only a test calls, is deleted (feature: core, type: build, size: easy, kind: state, after: none)
- view-list: `views()` and two comments name the seven views (feature: shell, type: build, size: easy, kind: docs, after: sky-lost-warnings)
- lint-feature-node: `specs/roadmap-run.json` says a feature with no node is a warning, as the lint does (feature: runner, type: task, size: easy, kind: docs, after: none)
- review-rounds: One rule says whether a PR gets a review now: none, round 1 or 2, or the cap (feature: autopilot, type: build, size: easy, kind: pure-fn, after: review-verdict-head)
- review-second-round: The review pass starts a second review for a new head or after a review that ended with no verdict, after the budget gate, and never a third (feature: autopilot, type: build, size: medium, kind: wiring, after: review-rounds)
- ladder-out-bug: A PR that hits the 2-review cap gets a bug in its repo and an item in Waiting on you (feature: autopilot, type: build, size: hard, kind: wiring, after: review-second-round)
- planner-brief-rules: The planner's prompt asks for one brief per issue and small batches through the queue (feature: autopilot, type: build, size: easy, kind: wiring, after: ladder-out-bug)
- instruction-place-out: The unused instruction-file code and its drift check are removed; AUTO-7 says so and AUTO-8 leaves the Spec (feature: autopilot, type: build, size: easy, kind: docs, after: planner-brief-rules)
- prompt-agents: A job's prompt starts with the target repo's `AGENTS.md` (feature: autopilot, type: build, size: easy, kind: wiring, after: instruction-place-out)
- handoff-neutral: A Claude handoff's item in Waiting on you no longer shows the ask's words (feature: waiting, type: build, size: medium, kind: wiring, after: waiting-handoffs-it)
- handoff-expiry: A Claude handoff left unopened for 7 days leaves Waiting on you (feature: waiting, type: build, size: medium, kind: wiring, after: handoff-neutral)
- summary-qwen: Local Qwen writes the handoff summary when the outgoing pool may not spend (feature: frontdoor, type: build, size: medium, kind: wiring, after: summary-tally)
- summary-note: The chat says when a move carried the earlier summary because no model could write a new one (feature: frontdoor, type: build, size: medium, kind: ui, after: summary-qwen)
- handoff-note: The chat says when a Claude handoff could not be added to Waiting on you (feature: frontdoor, type: build, size: medium, kind: ui, after: summary-note handoff-expiry)
- labeller-tally: A paid labeller call is a row of its own on the chat's thread (feature: frontdoor, type: build, size: medium, kind: state, after: summary-note)
- labeller-no-thread: A paid labeller call of an ask with no thread is a row in Switchboard's own file, and Reports counts it (feature: frontdoor, type: build, size: medium, kind: state, after: labeller-tally line-file-stores)
- cap-open-only: A snapshot is partial for issues or PRs only when an open one was left out (feature: github, type: build, size: medium, kind: data-shape, after: partial-warnings)
- held-restore-check: The second step of a restore checks the backup again and refuses when it changed (feature: backup, type: build, size: medium, kind: wiring, after: none)
- bare-ledger-id: A ledger id with no owner that fits two repos marks neither, and the views say so (feature: sky, type: build, size: medium, kind: wiring, after: read-star)
- banner-warnings: The line above the error banner no longer repeats the snapshot warnings (feature: shell, type: build, size: medium, kind: wiring, after: read-errors)
- report-bug-repo: The app's "Report a bug" opens its issue on this repo (feature: shell, type: build, size: easy, kind: ui, after: none)
- confirm-lock-scope: A confirm in the window holds the GitHub lock only for the re-read (feature: github, type: build, size: hard, kind: wiring, after: banner-warnings window-write-event)
- priority-write: The core writes the list of repos to watch into `priority.json`, and a list I picked never goes stale (feature: sky, type: build, size: medium, kind: state, after: none)
- priority-unpick: A repo taken off the list I picked is no longer read, shown or backed up weekly, its snapshot stays on disk, and the save says so (feature: github, type: build, size: medium, kind: wiring, after: priority-write)
- priority-cli: `switchboard repos` lists the repos to watch and `repos set` picks them and names each repo it takes off (feature: cli, type: build, size: medium, kind: wiring, after: priority-write priority-unpick)
- priority-settings: Settings has the list of repos to watch and names each repo a save takes off (feature: shell, type: build, size: medium, kind: ui, after: priority-cli priority-unpick)
- appimage-cli-bundle: The AppImage build puts the `switchboard` binary inside the bundle (feature: shell, type: build, size: medium, kind: packaging, after: none)
- appimage-cli-run: The AppImage started with arguments runs the bundled `switchboard` with them (feature: shell, type: build, size: medium, kind: wiring, after: appimage-cli-bundle priority-settings)
- milestone-1-0: Every open issue of a release 1.0 feature carries the `1.0` milestone (feature: core, type: task, size: easy, kind: docs, after: none)

unspecified:
- approval-lines: Who writes the dated approval line into SPEC.md and ROADMAP.md after you answer; it waits with the runner's faces, which my ruling of 2026-12-25 puts after 1.0 (waits on: runner-waiting)
- runner-faces: No face runs `specs/roadmap-run.json` or `specs/bug-loop.json` yet: the commands the specs mark `exists: false`, the git and GitHub adapters behind them, and the callers of `unit/job.rs` and `roadmap/units.rs::plan`. My ruling of 2026-12-25: after 1.0; planned, not built (waits on: runner-waiting-load)
- picked-lane: Whether `fleet run` honours a lane `fleet pick` already chose, or picks again; after 1.0, with `runner-faces` (waits on: unit-job)
- fleet-pick-exits: `fleet pick` answers with exits 3, 4 and 5; the runner reads only 0 and 75 today; after 1.0, with `runner-faces` (waits on: runner-engine)
- prose-done-when: `BasicChecks` reads a `done_when` written as prose as unmet, so the `check-release` step of `specs/bug-loop.json` cannot pass in a live run; after 1.0, with `runner-faces` (waits on: none)
- design-pass: The stage 8 design pass. My ruling of 2026-12-25 on how it is done: the assistant renders every view with sample data in a browser, takes a screenshot of each and drafts the `design-pass` issues from them; the drafts and the screenshots are shown to me before anything is filed or built. It is the last work before 1.0 and is not a build node until I have seen the drafts (waits on: shell-scenes)
- craft-atomic: Write state files through craft-libs' `craft-atomic` instead of a second copy. My ruling of 2026-12-25: yes, and the workspace's minimum Rust version goes from 1.80 to 1.95 or newer for it; it still waits for the save-relay side to land first, as its issue says, so it is not a build node yet (waits on: state-file)
- budget-after-1-0: Shared quota, fallback before output, the MCP reply budget, setup and doctor: one issue that needs splitting into four nodes. My ruling of 2026-12-25: parked until 1.0 ships (waits on: none)
- sky-after-1-0: The project prompt panel, stage to celestial body, and priority as distance from the centre have issues but no Spec yet. My ruling of 2026-12-25: parked until 1.0 ships (waits on: none)
- caldav-reader: WAIT-2's CalDAV reader has a trait and no implementation. My ruling of 2026-12-25 on U7: not for 1.0; planned for after 1.0, and no credential is stored until I say yes (waits on: none)
- it-triage: IT-3's `triage_job` has no caller and nothing reads `never_on`; it waits on the pipeline batch, U9 (waits on: none)
- review-ladder: What is left of R25's ladder after my ruling of 2026-12-25 capped reviews at 2 rounds (wave 13): `autopilot::review::step`, the climb to the next size, Opus and Fable, has no caller, and AUTO-3's "a larger fix is checked by the next size up" cannot be told from the PR until the fix's size is recorded (`review_fix_loc`, U9). The RULES change for the 2-round cap is mine to write in the pipeline repo, U14 (waits on: review-second-round)

## Build waves

A wave is a set of nodes handed out together. Every node in a wave has its `after` nodes done, or in the same wave and built before it. A node is done when its issue is closed, and a wave is done when all its nodes are. **The next wave is the first one in this table with a node that is not done.** Waves 1 to 5 and 7 to 12 are built. I answered the questions that held the rest on 2026-12-25 (`CHANGELOG.md`): wave 6 is my three answers built, and waves 13 to 17 are the rulings that are 1.0 work; what the rulings left open, or put after 1.0, is in `unspecified:` above. My second set of answers that day, to the nine questions the planning found, is folded into waves 6, 13, 14 and 16: three new nodes (`prompt-agents`, `handoff-note`, `priority-unpick`) and nine changed ones, and GH-3 is reworded in `SPEC.md`. My third set that day, two rulings, is in waves 14 and 16: one new node (`labeller-no-thread`: the cost of a paid labeller call with no chat thread goes in Switchboard's own file, not the fleet's ledger, and Reports counts it; the budget panel cannot, since its numbers are the fleet tool's percents) and three changed ones (`priority-unpick`, `priority-cli`, `priority-settings`: a save that takes a repo off the list names it and says it is no longer read, shown or backed up weekly). The nodes in the `nodes:` block above that are in no wave are done.

| Wave | What it is | Nodes, in build order | Inside the wave |
|---|---|---|---|
| 1 | The tests that pin code map wording give way to structural tests; the document prep | `map-test-core`, `map-test-tauri`, `map-test-face`, `spec-musts`, `glossary-runner`, `shell-scenes` | in parallel; no two change the same file |
| 2 | The code map revision: one line per source file, then the guards that keep it so | `map-core`, `map-github`, `map-sky-core`, `map-sky-face`, `map-waiting-reports`, `map-budget`, `map-backup`, `map-frontdoor`, `map-autopilot`, `map-runner`, `map-it`, `map-cli-mcp`, `map-shell-face`, `map-guards`; beside them `spec-fold` | one at a time in this order (each edits `docs/code-map.md`); `spec-fold` in parallel |
| 3 | The state-file module: one way to read, change and write a JSON state file | `state-file`, then `state-file-held`, `state-file-marks`, `state-file-backup`, `state-file-settings`, `state-file-runner`, `state-file-snapshot`, `state-file-autopilot` | `state-file` first; the seven moves in parallel, each adding its own code map line |
| 4 | Guarded writes: the rules guard and the write behind it in one core module, for both faces | `guarded-core`, `guarded-cli`, `guarded-mcp` | one at a time in this order |
| 5 | Read models: one core answer per view, with warnings, for the window, the CLI and MCP | `read-waiting`, `read-sky`, `read-constellation`, `read-star`, `read-reports`, `read-budget`, `read-errors` | one at a time in this order (each edits `crates/core/src/read/mod.rs`) |
| 6 | My three answers of 2026-12-25, built: one line-file module with the thread store, the bug ledger and the pool edit ledger on it; the snapshot store under its file's lock, and its callers; the learned pick in routing | `line-file-stores`, then `line-file-bugs`, `line-file-pool-edits`; `state-file-locks`, then `snapshot-change-sites`; `learned-pick`, then `learned-pick-ask` | the three chains in parallel, each chain in its order; `state-file-locks` and `line-file-bugs` one at a time (both change `GLOSSARY.md`), `state-file-locks` and `learned-pick-ask` one at a time (both change `SPEC.md`) |
| 7 | The 1.0 leftovers: Musts whose code is written and tested but that no face calls (found by the 2026-12-23 Spec check) | `review-verdict-head`, `budget-timer-claude`, `weekly-backup-waiting`, `write-refresh`, `poll-paging`, `waiting-age-refresh`, `waiting-carry`, `waiting-actions`, `queued-asks-list`, then `waiting-handoffs-it`, `runner-waiting-load`; beside them `spec-truth` | in parallel, except that the nodes changing `crates/core/src/waiting.rs` or `app/src/views/Waiting.tsx` go one at a time; these nodes get their issues from this file (`roadmap-units`) before the wave starts |
| 8 | A write shows at once: the window sends the `snapshot` event after a confirmed archive or restore and after a merge pass, every read records first-seen times, and `waiting` says the snapshot's age in the CLI and MCP | `window-write-event`, `seen-refresh-cli`, `seen-after-merge`, `waiting-age-mcp`, then `waiting-age-cli` | in parallel, except `seen-refresh-cli` then `waiting-age-cli`, one at a time (both change `crates/cli/src/cli.rs`) |
| 9 | A snapshot says what it left out: a read cut short at a cap is marked partial and every view warns of it, GH-1 states the caps, and the Sky's refusal keeps its "Left out" line | `snapshot-partial`, then `partial-warnings`; beside them `sky-lost-warnings` | `snapshot-partial` first, then `partial-warnings` (it reads the new field); `sky-lost-warnings` in parallel with both |
| 10 | The front door counts every call: the handoff summary call asks the budget gate first, and its tokens and cost are logged on the thread | `summary-budget`, then `summary-tally` | one at a time in this order (both change `crates/core/src/frontdoor/answer.rs`) |
| 11 | An item and a report say whose they are: an IT ticket item's source names its repo, and a weekly backup whose record fails still says what the backup did | `it-ticket-repo`, `backup-record-error` | in parallel; no two change the same source file |
| 12 | Small truths: code and comments that name things now gone, the view list, and a Spec check that promises more than the lint does | `stale-mentions`, `settings-temp-path`, `view-list`, `lint-feature-node` | in parallel; no two change the same source file |
| 13 | Reviews end: a PR gets at most 2 reviews, the second for a moved head or after a review that ended with no verdict, and only after the budget gate; at the cap a bug is filed in the project's repo and Waiting on you links to it; the planner's prompt asks for one brief per issue and small batches; the unused instruction-file code and AUTO-8 go, and a job's prompt starts with the target repo's `AGENTS.md` | `review-rounds`, `review-second-round`, `ladder-out-bug`, `planner-brief-rules`, `instruction-place-out`, `prompt-agents` | one at a time in this order (five change `crates/core/src/autopilot/passes.rs` or `SPEC.md`'s autopilot rows) |
| 14 | The front door says and counts: a handoff's item shows no ask words and expires after 7 days unopened; local Qwen writes the summary when the outgoing pool may not spend, and the chat says when none was written and when a handoff could not be added to Waiting on you; a paid labeller call is a row on the thread, or, for an ask with no thread, a row in Switchboard's own file that Reports counts | `handoff-neutral`, `handoff-expiry`, `summary-qwen`, `summary-note`, `handoff-note`, `labeller-tally`, `labeller-no-thread` | one at a time in this order (`waiting.rs`, then `frontdoor/answer.rs` and `ask.rs`; `summary-qwen` edits a test file `handoff-neutral` edits; `handoff-note` adds its field to `ChatReply` after `summary-note` added its own; `labeller-no-thread` is last: it moves the code `labeller-tally` put in `ask.rs`, and it needs wave 6's `line-file-stores` done) |
| 15 | Reads and writes say only what is so: a cap warning only when an open issue or PR was left out; a held restore checks its backup again; an ownerless ledger id that fits two repos marks neither; the banner stops repeating snapshot warnings; bug reports open on this repo; a confirm holds the GitHub lock only for the re-read | `cap-open-only`, `held-restore-check`, `bare-ledger-id`, `banner-warnings`, `report-bug-repo`, then `confirm-lock-scope` | in parallel, except `banner-warnings` then `confirm-lock-scope` (both change `app/src-tauri/src/commands.rs`) |
| 16 | A fresh install works: I pick the repos to watch in Settings or with `switchboard repos set` and Switchboard writes `priority.json` itself; a list I picked never goes stale, and a repo taken off it is no longer read, shown or backed up weekly while its snapshot and its backups stay on disk, and the save that takes it off says so in Settings and on the command line; the AppImage holds the `switchboard` binary and runs it when started with arguments | `priority-write`, `priority-unpick`, `priority-cli`, `priority-settings`; `appimage-cli-bundle`, then `appimage-cli-run` | each chain in its order, one node at a time (`priority-write` and `priority-unpick` both change `sky/priority.rs` and `SPEC.md`; `priority-cli` and `priority-settings` save through `github::live::pick`, which `priority-unpick` adds); the chains in parallel until `appimage-cli-run`, which comes after `priority-settings` (both change `app/src-tauri/src/main.rs` and `commands.rs`) |
| 17 | The milestone: every open issue of a release 1.0 feature carries `1.0` | `milestone-1-0` | a task on GitHub, no file changes; run it last, after the issues of waves 6 and 13 to 16 are made |

How to build one node (the same for a person, a paid model and a local model):

1. Open `roadmap/nodes/<id>.json`. `what` says what changes and in what order; `expectations` is the list the reviewer checks; `issue` is the issue number, and the issue body is the full brief (`AGENTS.md`, rule 2): it holds the exact text to paste and the line numbers, which the node file only summarises. `roadmap/briefs/<id>.md` is a copy of that body for a builder with no way to read GitHub; where the two differ the issue is right. A node with no `issue` yet is built from its node file alone.
2. Change only the files in `files_allowed`. A file in `test_files` that already exists is a locked test: it must pass unchanged unless `what` says to edit it.
3. Run every command in `verify` from the repo root. One marked `fail-before` must fail before the change and pass after it; one marked `pass` must pass after it. Then run the `tools/ci.sh` part for what you touched (`rust`, `app`, `face` or `lint`).
4. A node that adds, moves or deletes a source file changes that file's line in `docs/code-map.md` in the same pull request (`code_map_entries` names the files).
5. Open the pull request with `Closes #<issue>` and the verify output in its body (`AGENTS.md`, rules 4 and 5).

Sizes say who builds: an `easy` node is written so the local lane can do it from the node file and the issue's "Qwen brief"; `medium` and `hard` go to a paid lane; a failed job moves the issue up one size (`AGENTS.md`, rule 6). A `grilling` node is never built before its `question` is answered. `task` nodes change documents, or do a task on GitHub (`milestone-1-0`), and no code. A node of wave 6 that has an issue was a question before 2026-12-25: until its issue body is replaced, its `roadmap/briefs/<id>.md` is right where the two differ. The same holds for a node my second or third set of answers changed: its brief's last line says `Changed on 2026-12-25`.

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
| U4 priority source (answered 2026-12-25: I pick the repos in Settings and Switchboard writes the copy) | SKY-9, until wave 16 is built | a `priority.json` copied in by hand |
| U5 who lands pool edits | BUD-2 | local edit plus a Waiting on you item |
| U6 per-CLI instruction files (answered 2026-12-25: no file is placed; instructions go in the prompt) | which words the prompt carries (`prompt-instructions`) | the prompts say only the task |
| U7 CalDAV on this machine (answered 2026-12-25: not for 1.0, no stored credential) | WAIT-2 and the CalDAV tasks of WAIT-1, after 1.0 | Waiting on you lists everything else |
| U8 the labeller model | FD-2's small model | rules only |
| U9 the pipeline batch's extra fields, `never_on`, `it-triage` | CORE-4's extra fields, IT-3 | "not recorded"; no `it-triage` job |
| U13 the vault agent scripts | FD-1's trigger words | Harmon and the Therapist built in |
