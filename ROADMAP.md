# Roadmap: Switchboard

Updated: 2026-12-31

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

**Current state.** Stages 1 to 7, the `runner` feature, and Waves 1 to 37 are built ahead of stage 8 (the design pass; no face starts a runner before 1.0), and the history is in `CHANGELOG.md`.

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
- craft-atomic: Write state files and retrying renames through craft-libs craft-atomic on Rust 1.95 (feature: core, type: build, size: medium, kind: state, after: state-file)
- quota-lock-backoff: Shared per-pool quota lock and 429 Retry-After backoff across processes (feature: budget, type: build, size: medium, kind: state, after: craft-atomic)
- fallback-before-output: Chat model fallback only before first output token and per-turn token and dollar logging (feature: frontdoor, type: build, size: medium, kind: wiring, after: none)
- mcp-reply-budget: Cap claude-code MCP tools/call replies under 80 KiB with paged reply resources (feature: mcp, type: build, size: medium, kind: wiring, after: none)
- cli-setup-doctor: Transactional switchboard setup across R04 client paths and switchboard doctor stdio verification (feature: cli, type: build, size: medium, kind: wiring, after: craft-atomic)
- roadmap-cli-faces: CLI faces for roadmap lint, units, wire and drift in specs/roadmap-run.json (feature: runner, type: build, size: medium, kind: wiring, after: roadmap-units roadmap-drift)
- unit-frontier-claim-cli: CLI faces for unit frontier, next, claim and release with stale-claim reaping (feature: runner, type: build, size: medium, kind: wiring, after: roadmap-cli-faces unit-claim)
- unit-build-land-cli: CLI faces for unit job, red-check, codemap-check, open-pr and resolve (feature: runner, type: build, size: hard, kind: wiring, after: unit-frontier-claim-cli unit-land)
- bug-loop-cli: CLI faces for all fourteen bug intake, reproduction, fix, record and sibling-sweep subcommands (feature: runner, type: build, size: hard, kind: wiring, after: unit-build-land-cli bug-sweep)
- runner-waiting-score-cli: Fleet pick exit JSON preservation, waiting list and score sample CLI faces (feature: runner, type: build, size: medium, kind: wiring, after: runner-waiting run-scoring bug-loop-cli)
- runner-engine-placeholders: StepContext placeholder interpolation and unresolved-placeholder guard in Engine commands (feature: runner, type: build, size: medium, kind: state, after: runner-waiting-score-cli)
- waiting-answer-approval-cli: CLI face for waiting answer and atomic SPEC.md and ROADMAP.md approval line updates (feature: runner, type: build, size: medium, kind: wiring, after: runner-engine-placeholders)
- score-ledger-improver: Persistent ratings.jsonl ScoreStore with run-scorer deduplication and score list CLI face (feature: runner, type: build, size: medium, kind: state, after: waiting-answer-approval-cli)
- fleet-state-lease-tx: Multi-file Git object-tree lease transaction on fleet-state with lost-reply reconciliation (feature: runner, type: build, size: hard, kind: state, after: fleet-state-write unit-claim)
- runner-step-status-cli: CLI faces for spec status and spec step with dry-run placeholder checks (feature: runner, type: build, size: medium, kind: wiring, after: waiting-answer-approval-cli score-ledger-improver)
- workloop-backlog-progress: Dependency-ordered star backlog with locked-check readiness and persistent worktree stall guard (feature: local-only, type: build, size: medium, kind: state, after: none)
- workloop-judge: Three-valued check evaluator with full-round execution and files_allowed plus locked-test fencing (feature: local-only, type: build, size: medium, kind: pure-fn, after: workloop-backlog-progress)
- workloop-handoff: Harness-written per-turn handoff records persisted on disk from diff and check facts (feature: local-only, type: build, size: medium, kind: state, after: workloop-judge)
- workloop-packet: Probed-window catch-up packet builder preserving untrimmed star briefs and open unknowns (feature: local-only, type: build, size: medium, kind: pure-fn, after: workloop-handoff)
- workloop-run: Per-star workloop state machine with budget gates, try and round caps, escalation or split, and parked reports (feature: local-only, type: build, size: hard, kind: state, after: workloop-packet)
- workloop-readiness-brief: Brief compiler, star readiness classifier and ghost split star proposer for local-only stars (feature: local-only, type: build, size: medium, kind: pure-fn, after: workloop-packet)
- workloop-symbol-fence: Exported Rust and TypeScript symbol fence verifier catching removed protected symbols or unauthorized additions (feature: local-only, type: build, size: medium, kind: pure-fn, after: workloop-judge)
- workloop-qwen-shift-queue: Prefix-ordered local Qwen queue and overnight shift window scheduler for KV-cache reuse (feature: local-only, type: build, size: medium, kind: pure-fn, after: workloop-readiness-brief)
- workloop-replay-outer: Outer dependency-unblocking backlog loop and deterministic workloop replay bench (feature: local-only, type: build, size: medium, kind: state, after: workloop-run)
- workloop-cli-faces: CLI faces for switchboard workloop readiness, backlog, packet and replay (feature: local-only, type: build, size: medium, kind: wiring, after: workloop-qwen-shift-queue workloop-replay-outer)
- chat-sync-fleet-state: Deterministic chat thread JSONL sync and rating upsert merge over fleet-state (feature: chat-sync, type: build, size: medium, kind: state, after: fleet-state-lease-tx)
- loadouts-fleet-routing: Multi-machine loadout registry with 3-minute silence eviction and needs-matched routing (feature: loadouts, type: build, size: medium, kind: state, after: fleet-state-lease-tx)
- relay-wake-pull: Headless wake-then-pull relay protocol enforcing ADR 0001 commandless pings and actions.json checks (feature: relay, type: build, size: medium, kind: state, after: loadouts-fleet-routing)
- webhooks-shared-snapshot: Pure-Rust GitHub webhook HMAC-SHA256 verifier, event filter, nightly backfill and shared snapshot export (feature: webhooks, type: build, size: medium, kind: state, after: fleet-state-lease-tx)
- plugins-manifest-registry: Declarative plugin manifest validator and sandboxed extension registry enforcing core-shadow and MCP worktree guards (feature: plugins, type: build, size: medium, kind: pure-fn, after: none)
- platforms-mac-win-seams: Mac and Windows extended loadout probes, bundle descriptors and R34 owner-approved keychain command specs (feature: platforms, type: build, size: medium, kind: pure-fn, after: cli-setup-doctor)
- fleet-rust-budget-pace: Pure-Rust native fleet pool pace evaluator, burn-down override and AUTO-1 exit-75 spend gate (feature: fleet-rust, type: build, size: medium, kind: pure-fn, after: quota-lock-backoff)
- fleet-rust-ghq-throttle: Pure-Rust throttled GitHub create queue with keyed deduplication and secondary rate-limit requeue (feature: fleet-rust, type: build, size: medium, kind: state, after: craft-atomic)
- fleet-rust-pick-classify: Pure-Rust fleet job picker honouring IT-3 never_on exclusions and AUTO-9 done-card failure classifier (feature: fleet-rust, type: build, size: medium, kind: pure-fn, after: loadouts-fleet-routing)
- plugins-cli-faces: CLI faces for switchboard plugins validate and switchboard plugins list with role and worktree filtering (feature: plugins, type: build, size: medium, kind: wiring, after: plugins-manifest-registry)
- dashboard-parity-retirement-gate: Six-surface dashboard parity auditor and dated owner-approval retirement gate requiring strix-halo first (feature: dashboard, type: build, size: medium, kind: pure-fn, after: loadouts-fleet-routing)
- gamification-plugin-engine: Declarative Constellation Quests plugin manifest and deterministic star streak, XP and badge engine (feature: gamification, type: build, size: medium, kind: pure-fn, after: plugins-manifest-registry)
- caldav-vtodo-reader: Pure-Rust RFC 5545 VTODO directory reader and locked completion writer implementing waiting::CalDav with zero stored credentials (feature: waiting, type: build, size: medium, kind: state, after: craft-atomic)
- relay-cli-faces: CLI faces for switchboard relay ping-check and switchboard relay pull-dry enforcing ADR 0001 (feature: relay, type: build, size: medium, kind: wiring, after: relay-wake-pull)
- fleet-native-cli-faces: CLI faces for switchboard fleet-native budget, allow, pick and classify preserving exit codes 75 and 3/4/5 (feature: fleet-rust, type: build, size: medium, kind: wiring, after: fleet-rust-budget-pace fleet-rust-pick-classify)
- reports-cost-rollups: Pool spend, project outcome, unverified-check and work-tree move rollups over filtered job reports (feature: reports, type: build, size: medium, kind: pure-fn, after: labeller-no-thread)
- it-triage-native-planner: Pure-Rust IT ticket signature deduplicator and origin-excluded native triage job planner (feature: it, type: build, size: medium, kind: pure-fn, after: fleet-rust-pick-classify)
- workloop-sky-readiness-pricing: Sky star readiness badge annotator and longest blocking chain Qwen vs cloud cost estimator (feature: local-only, type: build, size: medium, kind: pure-fn, after: workloop-readiness-brief)
- fleet-rust-ledger-cards: Lock-guarded native machine ledger JSONL writer and atomic jobs/done card store (feature: fleet-rust, type: build, size: medium, kind: state, after: fleet-rust-pick-classify)
- fleet-native-ghq-ledger-cli: CLI subcommands for switchboard fleet-native ghq-enqueue, ghq-claim and card-record (feature: fleet-rust, type: build, size: medium, kind: wiring, after: fleet-rust-ghq-throttle fleet-rust-ledger-cards fleet-native-cli-faces)
- platforms-service-autostart: Pure-Rust logon autostart service descriptor generator for headless switchboard relay across Linux, macOS and Windows (feature: platforms, type: build, size: medium, kind: pure-fn, after: platforms-mac-win-seams relay-cli-faces)
- webhooks-incremental-apply: Incremental GitHub webhook payload applier over RepoSnapshot emitting shared fleet-state tree edits (feature: webhooks, type: build, size: medium, kind: state, after: webhooks-shared-snapshot)
- chat-sync-lease-publisher: Batch chat thread discovery, bidirectional reconciliation and leased fleet-state publisher (feature: chat-sync, type: build, size: medium, kind: state, after: chat-sync-fleet-state)
- loadouts-heartbeat-publisher: Remote loadout hydrator and 60-second heartbeat tick publisher with 180-second silence eviction (feature: loadouts, type: build, size: medium, kind: state, after: loadouts-fleet-routing)
- dashboard-cli-faces: CLI faces for switchboard dashboard parity and retire-check over the dated owner-approval retirement gate (feature: dashboard, type: build, size: medium, kind: wiring, after: dashboard-parity-retirement-gate)
- fleet-rust-actions-index: Pure-Rust native fleet actions and live context-window resolver eliminating Python fleet actions subprocesses (feature: fleet-rust, type: build, size: medium, kind: data-shape, after: fleet-rust-ledger-cards)
- frontdoor-implicit-weights: Configurable post-1.0 implicit-signal routing weighter, reviewer-fix share computer and bounded exploration picker (feature: frontdoor, type: build, size: medium, kind: state, after: learned-pick-ask)
- workloop-prep-locked-checks: Pure-Rust prep-loop node-to-StarSpec compiler enforcing disjoint files_allowed and locked_test_files fences (feature: local-only, type: build, size: medium, kind: data-shape, after: workloop-readiness-brief)
- waiting-caldav-sync: Pure-Rust CalDAV-to-Waiting item synchronizer, first-seen carrier and completion dispatcher with zero stored credentials (feature: waiting, type: build, size: medium, kind: state, after: caldav-vtodo-reader)
- caldav-cli-faces: CLI faces for switchboard caldav list and complete over DirectoryCalDav and caldav_sync (feature: cli, type: build, size: medium, kind: wiring, after: waiting-caldav-sync)
- relay-outbox-coalescer: Commandless ADR 0001 wake-ping outbox and per-machine burst coalescer routed by active LoadoutRegistry needs (feature: relay, type: build, size: medium, kind: state, after: relay-wake-pull loadouts-heartbeat-publisher)
- webhooks-backfill-reconciler: Startup and nightly GitHub webhook backfill reconciler healing drifted RepoSnapshots and emitting fleet-state tree edits (feature: webhooks, type: build, size: medium, kind: state, after: webhooks-incremental-apply)
- autopilot-review-fix-ladder: Pure-Rust AUTO-3 fix-size review escalation advisor honouring SMALL_FIX_LOC and the 2-round cap (feature: autopilot, type: build, size: medium, kind: state, after: review-second-round)
- gamification-ledger-projector: Pure-Rust RepoSnapshot and JobRow star-closure projector feeding the Constellation Quests engine (feature: gamification, type: build, size: medium, kind: state, after: gamification-plugin-engine)
- quests-cli-faces: CLI faces for switchboard quests summary and badges over Constellation Quests and snapshot-ledger projection (feature: gamification, type: build, size: medium, kind: wiring, after: gamification-ledger-projector)
- fleet-rust-status-monitor: Pure-Rust native fleet status active in-flight job monitor and stale-run detector (feature: fleet-rust, type: build, size: medium, kind: state, after: fleet-rust-actions-index)
- workloop-wall-clock-policy: Per-star size wall-clock and quiet-output turn timeout policy and unverified-check merge blocker (feature: local-only, type: build, size: medium, kind: pure-fn, after: workloop-prep-locked-checks)
- relay-outbox-lease-sync: Commandless ADR 0001 fleet-state wake-outbox publisher and remote machine wake consumer (feature: relay, type: build, size: medium, kind: state, after: relay-outbox-coalescer)
- platforms-gamemode-memory-probe: Pure-Rust SteamOS Game Mode display session classifier and llama-swap co-resident labeller memory planner (feature: platforms, type: build, size: medium, kind: pure-fn, after: platforms-service-autostart)
- fleet-native-actions-cli: CLI subcommands for switchboard fleet-native actions and live context-window lookup (feature: fleet-rust, type: build, size: medium, kind: wiring, after: fleet-rust-actions-index fleet-native-ghq-ledger-cli)
- webhooks-delivery-dedup-sync: Lock-guarded X-GitHub-Delivery replay deduplicator and leased fleet-state webhook publisher (feature: webhooks, type: build, size: medium, kind: state, after: webhooks-backfill-reconciler)
- workloop-context-trim-refit: In-process context overflow limit parser, UTF-8 output cappers and single-refit transcript trimmer (feature: local-only, type: build, size: medium, kind: pure-fn, after: workloop-wall-clock-policy)
- it-triage-waiting-bridge: Pure-Rust IT triage escalation and Waiting on you synchronizer carrying first-seen timestamps (feature: it, type: build, size: medium, kind: state, after: it-triage-native-planner waiting-caldav-sync)
- workloop-prep-pricing-cli: CLI subcommands for switchboard workloop prep and sky-pricing over prep fences and longest-chain cost estimation (feature: local-only, type: build, size: medium, kind: wiring, after: workloop-sky-readiness-pricing workloop-prep-locked-checks workloop-cli-faces)
- webhooks-cli-faces: CLI faces for switchboard webhooks verify, apply-dry and backfill-plan (feature: webhooks, type: build, size: medium, kind: wiring, after: webhooks-backfill-reconciler)

unspecified:
- picked-lane: Whether `fleet run` honours a lane `fleet pick` already chose, or picks again; after 1.0, with `runner-faces` (waits on: unit-job)
- design-pass: The stage 8 design pass. My ruling of 2026-12-25 on how it is done: the assistant renders every view with sample data in a browser, takes a screenshot of each and drafts the `design-pass` issues from them; the drafts and the screenshots are shown to me before anything is filed or built. It is the last work before 1.0 and is not a build node until I have seen the drafts (waits on: shell-scenes)
- sky-after-1-0: The project prompt panel, stage to celestial body, and priority as distance from the centre have issues but no Spec yet. My ruling of 2026-12-25: parked until 1.0 ships (waits on: none)
- caldav-reader: WAIT-2's CalDAV reader has a trait and no implementation. My ruling of 2026-12-25 on U7: not for 1.0; planned for after 1.0, and no credential is stored until I say yes (waits on: none)
- it-triage: IT-3's `triage_job` has no caller and nothing reads `never_on`; it waits on the pipeline batch, U9 (waits on: none)
- review-ladder: What is left of R25's ladder after my ruling of 2026-12-25 capped reviews at 2 rounds (wave 13): `autopilot::review::step`, the climb to the next size, Opus and Fable, has no caller, and AUTO-3's "a larger fix is checked by the next size up" cannot be told from the PR until the fix's size is recorded (`review_fix_loc`, U9). The RULES change for the 2-round cap is mine to write in the pipeline repo, U14 (waits on: review-second-round)

## Build waves

A wave is a set of nodes handed out together. Every node in a wave has its `after` nodes done, or in the same wave and built before it. A node is done when its issue is closed, and a wave is done when all its nodes are. **The next wave is the first one in this table with a node that is not done.**

Waves **1 to 87** are built across the roadmap graph below: Waves 1 to 17 complete the remaining `release: 1.0` units, Waves 18 to 22 land `craft-atomic`, cross-process quota lock/backoff, pre-output chat fallback, 80 KiB MCP reply pagination, and transactional `setup`/`doctor`, Waves 23 to 27 complete the `roadmap-run` and `bug-loop` runner CLI faces, Waves 28 to 32 complete placeholder interpolation, `waiting answer` approval lines, persistent `ratings.jsonl` scoring, multi-file `fleet-state` lease transactions, and `spec status`/`step`, and Waves 33 to 37 implement `crates/core/src/workloop/` (`backlog`, `progress`, `judge`, `handoff`, `packet`, `run`).

| Wave | Status | What it is | Nodes, in build order | Inside the wave |
|---|---|---|---|---|
| 1 | Done | Structural code map tests replace wording pins; document prep | `map-test-core`, `map-test-tauri`, `map-test-face`, `spec-musts`, `glossary-runner`, `shell-scenes` | merged (`#559`) |
| 2 | Done | Code map revision: one line per source file, then structural guards | `map-core` .. `map-guards`, `spec-fold` | merged (`#559`) |
| 3 | Done | Shared `state_file` module across nine JSON state stores | `state-file`, `state-file-held`, `state-file-marks`, `state-file-backup`, `state-file-settings`, `state-file-runner`, `state-file-snapshot`, `state-file-autopilot` | merged (`#559`) |
| 4 | Done | Guarded writes unified in `core::guarded` for CLI and MCP | `guarded-core`, `guarded-cli`, `guarded-mcp` | merged (`#560`) |
| 5 | Done | Unified core read models (`read/*`) with warnings across all faces | `read-waiting`, `read-sky`, `read-constellation`, `read-star`, `read-reports`, `read-budget`, `read-errors` | merged (`#560`) |
| 6 | Done | Shared `line_file` module; `SnapshotStore` file lock + in-place stamps; FD-4 learned pick wired into routing | `line-file-stores`, `line-file-bugs`, `line-file-pool-edits`, `state-file-locks`, `snapshot-change-sites`, `learned-pick`, `learned-pick-ask` | merged (`#622`) |
| 7 | Done | 1.0 leftovers wired into faces (verdict sha, Claude budget push, weekly backup outcomes, paging, waiting age/actions/handoffs/runner) | `review-verdict-head` .. `spec-truth` | merged (`#573`) |
| 8 | Done | Snapshot event after writes; first-seen timestamps on CLI refresh & merge; waiting snapshot age in CLI and MCP | `window-write-event`, `seen-refresh-cli`, `seen-after-merge`, `waiting-age-mcp`, `waiting-age-cli` | merged (`#590`) |
| 9 | Done | Partial snapshot cap tracking (`RepoSnapshot::partial`) and warnings across read models | `snapshot-partial`, `partial-warnings`, `sky-lost-warnings` | merged (`#590`) |
| 10 | Done | Handoff summary call budget gate and token/cost tally on thread | `summary-budget`, `summary-tally` | merged (`#590`) |
| 11 | Done | IT ticket item repo attribution; weekly backup outcome preserved on Waiting record error | `it-ticket-repo`, `backup-record-error` | merged (`#590`) |
| 12 | Done | Stale mentions cleanup, `settings::temp_path` removal, 7-view list sync, roadmap lint spec wording | `stale-mentions`, `settings-temp-path`, `view-list`, `lint-feature-node` | merged (`#590`) |
| 13 | Done | 2-round review cap with budget gate, project bug + Waiting item at cap, PM batch rules, `AGENTS.md` prompt prefix, removal of `autopilot/instructions.rs` | `review-rounds`, `review-second-round`, `ladder-out-bug`, `planner-brief-rules`, `instruction-place-out`, `prompt-agents` | merged (`#622`) |
| 14 | Done | Neutral 7-day expiring handoffs, Qwen summary fallback, summary/handoff chat notes, paid labeller tally on thread and threadless `labelling-costs.jsonl` report | `handoff-neutral`, `handoff-expiry`, `summary-qwen`, `summary-note`, `handoff-note`, `labeller-tally`, `labeller-no-thread` | completed |
| 15 | Done | Open-only cap warnings, held-restore manifest re-check, ambiguous ownerless ledger warning, banner warning dedup, bug report repo URL, scoped confirm lock | `cap-open-only`, `held-restore-check`, `bare-ledger-id`, `banner-warnings`, `report-bug-repo`, `confirm-lock-scope` | completed |
| 16 | Done | Self-written `priority.json` (`picked: true`), unpicked repo filtering + `Taken off the list` notice in CLI and Settings, bundled `switchboard` CLI inside AppImage and argv handoff | `priority-write` -> `priority-unpick` -> `priority-cli` -> `priority-settings`; `appimage-cli-bundle` -> `appimage-cli-run` | completed |
| 17 | Done | GitHub milestone hygiene: every open issue of a `release: 1.0` feature carries `1.0` | `milestone-1-0` | verified on GitHub |
| 18 | Done | Workspace MSRV 1.95 and atomic whole-file writes + retrying renames via `craft-atomic` (`#503`) | `craft-atomic` | completed |
| 19 | Done | Cross-process quota pool `FileLock` and atomic `429` `Retry-After` backoff (`#494` part 1) | `quota-lock-backoff` | completed |
| 20 | Done | Streamed chat pre-output-only fallback guard and per-turn token/dollar logging (`#494` part 2) | `fallback-before-output` | completed |
| 21 | Done | 80 KiB `claude-code` MCP reply budget with lossless UTF-8 resource pagination (`#494` part 3) | `mcp-reply-budget` | completed |
| 22 | Done | Transactional `switchboard setup` across R04 client configs and `switchboard doctor` (`#494` part 4) | `cli-setup-doctor` | completed |
| 23 | Done | CLI faces for `roadmap lint`, `units`, `wire` and `drift` matching `specs/roadmap-run.json` | `roadmap-cli-faces` | completed |
| 24 | Done | CLI faces for `unit frontier`, `next`, `claim` and `release` with stale-claim reaping | `unit-frontier-claim-cli` | completed |
| 25 | Done | CLI faces for `unit job`, `red-check`, `codemap-check`, `open-pr` and `resolve` | `unit-build-land-cli` | completed |
| 26 | Done | CLI faces for all fourteen `bug-loop` intake, repro, fix, record and sibling-sweep subcommands | `bug-loop-cli` | completed |
| 27 | Done | Fleet `pick` exit `3`/`4`/`5` JSON preservation, `waiting list` and `score sample` CLI faces, and live spec flags | `runner-waiting-score-cli` | completed |
| 28 | Done | `StepContext` placeholder interpolation (`<repo>`, `<issue>`, `<unit>`, `<batch_file>`, `<card.json>`, `<job.json>`) in `Engine` | `runner-engine-placeholders` | completed |
| 29 | Done | `switchboard waiting answer` CLI face and atomic `SPEC.md` / `ROADMAP.md` dated approval lines (`sync_approval_line`) | `waiting-answer-approval-cli` | completed |
| 30 | Done | Persistent `<state>/ledger/ratings.jsonl` `ScoreStore` on `line_file`, deduplicated sampling, and `switchboard score list` | `score-ledger-improver` | completed |
| 31 | Done | Multi-file Git object-tree lease transaction (`unit::lease::LeaseStore`) on `fleet-state` with lost-reply reconciliation | `fleet-state-lease-tx` | completed |
| 32 | Done | `switchboard spec status` and `switchboard spec step` (`--dry-run`, `--var`) CLI faces over `StateStore` and `Engine` | `runner-step-status-cli` | completed |
| 33 | Done | `workloop::backlog` dependency-ordered ready stars and `workloop::progress` two-unchanged-turn `StallGuard` | `workloop-backlog-progress` | completed |
| 34 | Done | `workloop::judge` three-valued check evaluator (`Good`, `Passed`, `NotGood`, `Unverified`) and `files_allowed` fence | `workloop-judge` | completed |
| 35 | Done | `workloop::handoff` harness-written per-turn `HandoffRecord` and `HandoffStore` | `workloop-handoff` | completed |
| 36 | Done | `workloop::packet` probed-window catch-up packet builder sharing helpers with `frontdoor::packet` | `workloop-packet` | completed |
| 37 | Done | `workloop::run` per-star state machine (`StarDriver`) turning `crates/core/src/workloop/` **present** in `docs/code-map.md` | `workloop-run` | completed |
| 38 | Done | `workloop::readiness` brief compiler, star readiness classifier and ghost split star proposer | `workloop-readiness-brief` | completed |
| 39 | Done | `workloop::symbols` Rust and TypeScript exported symbol fence verifier | `workloop-symbol-fence` | completed |
| 40 | Done | `workloop::queue` prefix-ordered local Qwen queue and overnight shift scheduler | `workloop-qwen-shift-queue` | completed |
| 41 | Done | `workloop::outer` dependency-unblocking outer backlog loop and deterministic replay bench | `workloop-replay-outer` | completed |
| 42 | Done | `switchboard workloop` CLI faces (`readiness`, `backlog`, `packet`, `replay`) | `workloop-cli-faces` | completed |
| 43 | Done | `frontdoor::sync` chat thread JSONL synchronization and rating-upsert merge over `fleet-state` | `chat-sync-fleet-state` | completed |
| 44 | Done | `loadouts` multi-machine loadout registry, 3-minute silence eviction, and needs-matched routing | `loadouts-fleet-routing` | completed |
| 45 | Done | `relay` ADR 0001 wake-then-pull protocol, nonce/skew inbox, and `AbilitiesIndex` job gate | `relay-wake-pull` | completed |
| 46 | Done | `github::webhooks` pure-Rust SHA-256/HMAC-SHA256 verifier, Funnel path receiver, and shared snapshot backfill | `webhooks-shared-snapshot` | completed |
| 47 | Done | `plugins` declarative manifest validator and extension registry enforcing `CORE-3` and `MCP-1`/`MCP-3` guards | `plugins-manifest-registry` | completed |
| 48 | Done | `platforms_ext` Mac and Windows extended loadout probes, bundle descriptors, and `R34` keychain command specs | `platforms-mac-win-seams` | completed |
| 49 | Done | `fleet_native::budget` pure-Rust pool pace evaluator, burn-down override, and `AUTO-1` exit-75 spend gate | `fleet-rust-budget-pace` | completed |
| 50 | Done | `fleet_native::ghq` pure-Rust throttled GitHub create queue (`GH-4`) with keyed deduplication and `429` requeue | `fleet-rust-ghq-throttle` | completed |
| 51 | Done | `fleet_native::pick` pure-Rust `never_on`/`not_on` job picker (`IT-3`) and done-card failure classifier (`AUTO-9`) | `fleet-rust-pick-classify` | completed |
| 52 | Done | `switchboard plugins` CLI faces (`validate`, `list`) with role and worktree MCP filtering | `plugins-cli-faces` | completed |
| 53 | Done | `dashboard` six-surface parity auditor and dated (`> 2026-11-08`) owner-approval retirement gate | `dashboard-parity-retirement-gate` | completed |
| 54 | Done | `gamification` declarative plugin manifest and deterministic star streak, XP, and badge engine | `gamification-plugin-engine` | completed |
| 55 | Done | `caldav` pure-Rust RFC 5545 `VTODO` directory reader and completion writer (`WAIT-1`, `WAIT-2`, `U7`) | `caldav-vtodo-reader` | completed |
| 56 | Done | `switchboard relay` CLI faces (`ping-check`, `pull-dry`) enforcing ADR 0001 commandless wake-then-pull | `relay-cli-faces` | completed |
| 57 | Done | `switchboard fleet-native` CLI faces (`budget`, `allow`, `pick`, `classify`) over pure-Rust `fleet_native` | `fleet-native-cli-faces` | completed |
| 58 | Done | `reports` pool spend, project outcome, unverified-check, and work-tree move rollups (`REP-3`) | `reports-cost-rollups` | completed |
| 59 | Done | `it` native signature deduplicator (`IT-2`) and origin-excluded triage job planner (`IT-3`) | `it-triage-native-planner` | completed |
| 60 | Done | `workloop` Sky star readiness badge annotator and longest-chain Qwen vs cloud cost estimator (`SKY-7`) | `workloop-sky-readiness-pricing` | completed |
| 61 | Done | `fleet-rust` locked machine ledger JSONL writer and collision-free atomic `jobs/done` card store (`U9`) | `fleet-rust-ledger-cards` | completed |
| 62 | Done | `switchboard fleet-native` CLI subcommands (`ghq-enqueue`, `ghq-claim`, `card-record`) | `fleet-native-ghq-ledger-cli` | completed |
| 63 | Done | `platforms` logon autostart service descriptor generator for headless `switchboard relay` (`systemd`, `launchd`, Windows Task XML) | `platforms-service-autostart` | completed |
| 64 | Done | `webhooks` incremental `RepoSnapshot` event applier resetting PR `ci_on_head` on SHA updates and closing merged-PR issues | `webhooks-incremental-apply` | completed |
| 65 | Done | `chat-sync` batch thread discovery, bidirectional merge, and single-transaction `LeaseStore` publisher | `chat-sync-lease-publisher` | completed |
| 66 | Done | `loadouts` remote loadout hydrator and 60-second heartbeat tick publisher with 180-second silence eviction | `loadouts-heartbeat-publisher` | completed |
| 67 | Done | `switchboard dashboard` CLI faces (`parity`, `retire-check`) enforcing post-2026-11-08 owner approval | `dashboard-cli-faces` | completed |
| 68 | Done | `fleet-rust` native `actions.json`/`config.json` loader and `U12` per-machine live context-window resolver | `fleet-rust-actions-index` | completed |
| 69 | Done | `frontdoor` configurable implicit-signal weighter, `U11` `SMALL_FIX_LOC` share computer, and `U10` bounded exploration picker | `frontdoor-implicit-weights` | completed |
| 70 | Done | `local-only` prep-loop node-to-`StarSpec` compiler enforcing disjoint `files_allowed` and locked-test fences | `workloop-prep-locked-checks` | completed |
| 71 | Done | `waiting` CalDAV-to-Waiting item synchronizer, first-seen carrier, and completion dispatcher (`WAIT-1`..`WAIT-3`, `U7`) | `waiting-caldav-sync` | completed |
| 72 | Done | `switchboard caldav` (`list`, `complete`) CLI faces with job-worktree write refusal | `caldav-cli-faces` | completed |
| 73 | Done | `relay` commandless ADR 0001 wake-ping outbox and per-machine burst coalescer routed by active `LoadoutRegistry` needs | `relay-outbox-coalescer` | completed |
| 74 | Done | `webhooks` startup and nightly backfill reconciler healing drifted `RepoSnapshot`s and emitting `fleet-state` tree edits | `webhooks-backfill-reconciler` | completed |
| 75 | Done | `autopilot` `AUTO-3` / `U9` / `U11` fix-size review escalation advisor honouring `SMALL_FIX_LOC` (30) and `MAX_ROUNDS` (2) | `autopilot-review-fix-ladder` | completed |
| 76 | Done | `gamification` `RepoSnapshot` + `JobRow` star-closure projector feeding `Constellation Quests` | `gamification-ledger-projector` | completed |
| 77 | Done | `switchboard quests` (`summary`, `badges`) CLI faces over `Constellation Quests` | `quests-cli-faces` | completed |
| 78 | Done | `fleet-rust` native `fleet status` active in-flight job monitor and stale/silent/skewed run detector | `fleet-rust-status-monitor` | completed |
| 79 | Done | `local-only` per-star size wall-clock and quiet-output turn timeout policy and unverified-check merge gate | `workloop-wall-clock-policy` | completed |
| 80 | Done | `relay` commandless ADR 0001 `fleet-state` wake-outbox publisher and target-machine wake consumer | `relay-outbox-lease-sync` | completed |
| 81 | Done | `platforms` `U1` SteamOS Game Mode display classifier and `U8` `llama-swap` co-resident labeller memory planner | `platforms-gamemode-memory-probe` | completed |
| 82 | Done | `switchboard fleet-native` (`actions`, `window`) CLI subcommands over `fleet_native::actions` | `fleet-native-actions-cli` | completed |
| 83 | Done | `webhooks` lock-guarded `X-GitHub-Delivery` replay deduplicator and leased `fleet-state` webhook publisher | `webhooks-delivery-dedup-sync` | completed |
| 84 | Done | `local-only` context overflow error limit parser, UTF-8-safe output cappers, and single-refit transcript trimmer | `workloop-context-trim-refit` | completed |
| 85 | Done | `it` native triage escalation and `Waiting on you` synchronizer carrying first-seen timestamps (`IT-2`, `IT-3`, `WAIT-1`) | `it-triage-waiting-bridge` | completed |
| 86 | Done | `switchboard workloop` (`prep`, `sky-pricing`) CLI subcommands over locked-check fences and chain pricing | `workloop-prep-pricing-cli` | completed |
| 87 | Done | `switchboard webhooks` (`verify`, `apply-dry`, `backfill-plan`) CLI faces | `webhooks-cli-faces` | completed |

### How to execute any node cold (Local Qwen 4 / OpenCode / Swarm Builders)

1. **Read only the unit block below (plus `roadmap/nodes/<id>.json` and `roadmap/briefs/<id>.md`).** Every remaining unit block below names the exact files, struct/function signatures, JSON contracts, `docs/code-map.md` lines, and guardrails so you never need to guess architecture or hunt across crates.
2. **Respect `files_allowed` strictly.** Touch only the files listed under **Exact Code Locations**. Every file listed under **Do-Not-Touch Guardrails** (especially locked tests) must pass unedited unless an explicit 1-line struct-literal update is specified. Any `#[cfg(test)] mod` in a Rust source file must sit at the very bottom of the file (clippy `items_after_test_module`).
3. **Keep `docs/code-map.md` structural invariants green.** Every non-test `.rs`, `.ts`, `.tsx` or `.css` source file under `crates/*/src/`, `app/src-tauri/src/` and `app/src/` must have one line matching `` `path` · present · one sentence `` at **<= 400 UTF-8 bytes** with **zero `#<digit>` issue numbers**, and bump line 3 `Updated: YYYY-MM-DD`.
4. **Respect `tools/arch_lint.py` & `rules::guard`.** Never call `@tauri-apps/api/core`, `fetch`, `XMLHttpRequest`, or `WebSocket` in `app/src/` outside `app/src/core.ts`. Never add `Command::new` outside `SPAWN_ALLOWLIST` in `tools/arch_lint.py` (unless the unit explicitly updates `SPAWN_ALLOWLIST`). If MCP tool schemas/registrations change, run `python3 -I tools/arch_lint.py --write-mcp-tools`.
5. **Public repo privacy (R01).** Never put personal names, tester names, personal e-mails, `/home/<user>` paths, or local machine hostnames in code, tests, comments, commits, or PR descriptions.

### Surgical Wave & Unit Specifications (Local-Model Ready)

#### Wave 14 (Remaining Unit) — Threadless Paid Labeller Cost Ledger & Report

##### Unit 14.7 — `labeller-no-thread` (`#621`)
1. **Wave ID, Goal & Dependencies**
   - **Wave:** 14 | **Node:** `labeller-no-thread` | **Issue:** `#621` | **Feature:** `feature:frontdoor` (`FD-2`, `FD-11`, `REP-1`)
   - **Prerequisites (`after`):** `labeller-tally` (`#604`, merged), `line-file-stores` (`#555`, merged) — **UNBLOCKED**
   - **Target Tier:** `medium` → `Gemini Helium (High)` (or local `Qwen4-35B-A3B` with full brief)
   - **Goal:** Record paid labeller fallback costs for asks that end without a chat thread (top-level Claude handoffs or failed/refused asks) in `<data>/labelling-costs.jsonl`, surface them as one aggregated `labelling` report in Reports (window, CLI, MCP), and emit a non-fatal warning when the file is unreadable without touching the fleet ledger or Budget view.
2. **Exact Code Locations**
   - **Create:** `crates/core/src/frontdoor/label_costs.rs` (`LABEL_COSTS_FILE`, `LABEL_COSTS_LOCK_WAIT`, `path`, `row`, `record`, `read`).
   - **Edit:** `crates/core/src/frontdoor/mod.rs` — add `pub mod label_costs;` right after `pub mod implicit_log;`.
   - **Edit:** `crates/core/src/line_file.rs` — update `//!` module header only to list `frontdoor::label_costs` as the fourth store on `line_file`.
   - **Edit:** `crates/core/src/frontdoor/ask.rs` — extract `pub fn tally_label(data_dir: &Path, spent: &LabelSpent, thread: Option<&str>, now: UnixSeconds) -> Result<(), CoreError>` and private `fn real_reply(...) -> Result<ChatReply, CoreError>`; log spend via `tally_label` on both `Ok` (thread or `None`) and `Err` (`None`), never on `dry_run`.
   - **Edit:** `crates/core/src/reports.rs` — add `LABELLING_ID`, `LABELLING_TITLE`, `LABELLING_NOT_CHECKED`, `pub fn from_labelling(rows: &[JobRow]) -> Option<Report>`, and add `#[serde(skip_serializing_if = "Option::is_none")] pub labelling: Option<String>` to `ReportsAnswer`.
   - **Edit:** `crates/core/src/read/reports.rs` — add `pub labelling: Option<String>` to `ReportsRead`; in `load`, read `label_costs::read(data)` when `data` is `Some`, append filtered `from_labelling(&rows)` last on `Ok`, or store error text in `labelling` on `Err` and emit `Warning { file: "labelling costs".into(), reason }` in `ReportsRead::warnings()`.
   - **Edit:** `app/src-tauri/src/commands.rs` — pass `labelling: read.labelling` in the `reports` command's `ReportsAnswer` literal.
   - **Edit:** `app/src/views/Reports.tsx` — add `labelling?: string | null` to `ReportsAnswer`, preserve non-empty `labelling` in `answerOf`, track `labelling` state alongside `warnings`, and render `<p>{`Labelling costs not on a chat thread were left out: ${labelling}`}</p>` inside the alert block.
   - **Edit:** `SPEC.md` — `FD-2` row first cell only: after `(never on a dry run).` append: `` A paid labelling call's tokens and cost are logged: on the chat's thread, or, when the ask ends with no thread, in `labelling-costs.jsonl` in the app data folder, which Reports shows as one report; the fleet's ledger is not written and the budget panel does not count it. `` (<= 800 chars, no `#N`).
   - **Edit:** `crates/core/tests/reports_thread_warning.rs` — add `labelling: None,` to the two `ReportsAnswer` struct literals only.
   - **Create tests:** `crates/core/tests/fd_label_costs.rs`, `crates/core/tests/read_reports_labelling.rs`, `crates/cli/tests/reports_labelling_cli.rs`, `app/src/views/ReportsLabelling.test.tsx`.
   - **Edit `docs/code-map.md`:**
     - Add `label_costs` to `src/frontdoor/` in the `## Layout` fenced tree.
     - Add after `crates/core/src/frontdoor/implicit_log.rs`:
       `` `crates/core/src/frontdoor/label_costs.rs` · present · FD-2, FD-11: paid labeller calls for asks with no chat thread in `<data>/labelling-costs.jsonl` (`line_file`): `record`, `read`, `row`, `path`. ``
     - Update in place (`<= 400` bytes, no `#N`): `crates/core/src/frontdoor/ask.rs`, `crates/core/src/reports.rs`, `crates/core/src/read/reports.rs`, `app/src/views/Reports.tsx`.
3. **Concrete Specification**
   - `label_costs::row(spent, now)` returns `JobRow { id: Some(format!("labelling-{now}")), role: Some(LABELLER_ROLE.into()), lane: Some(spent.service.clone()), model: Some(spent.model.clone()), tokens_in: spent.tokens_in, tokens_out: spent.tokens_out, tokens: spent.tokens_in.zip(spent.tokens_out).map(|(a, b)| a.saturating_add(b)), cost_usd: spent.cost_usd, source: RowSource::Chat, ..JobRow::default() }` (`handoff_id: None`).
   - `label_costs::record(data_dir, spent, now)` creates `data_dir` (`CoreError::Io`), acquires `FileLock::take(&path(data_dir), Duration::from_secs(10))`, serializes `row` (`CoreError::Parse`), and calls `line_file::append`.
   - `label_costs::read(data_dir)` calls `line_file::read(&path(data_dir))?` unlocked and parses each line as `JobRow`, returning `CoreError::Parse(format!("{}: line {n}: {e}", path.display()))` on any invalid or blank line.
   - `reports::from_labelling(rows)` returns `None` if `rows.is_empty()`, else `Report` with `id: "labelling"`, `title: Some("Labelling calls not on a chat thread")`, `outcome: "not recorded"`, `not_checked: vec!["a labelling call runs no build, test or lint"]`, `cost.pool`: last row's `lane`, `cost.tokens`: sum of `tokens`, `cost.usd`: sum of `cost_usd`.
   - `SPAWN_ALLOWLIST` / `rules::guard`: no new process spawn, no MCP schema change, no `budget.rs` or fleet ledger writes.
4. **Do-Not-Touch Guardrails**
   - Do NOT edit `crates/core/src/budget.rs`, `crates/core/src/read/budget.rs`, `app/src/views/Budget.tsx`, or `crates/cli/src/*`.
   - Locked tests (must pass unedited): `fd_labeller_tally.rs`, `fd_headless.rs`, `fd_thread.rs`, `line_file.rs`, `read_reports.rs`, `reports_load.rs`, `reports_build.rs`, `waiting_reports_cli.rs`, `mcp_read.rs`, `Reports.test.tsx`, `ReportsWarning.test.tsx`, `ReportsFilter.test.tsx`.
5. **Exact Fast Verification Commands & Done Criteria**
   - Scoped checks:
     - `cargo test -p switchboard-core --test fd_label_costs --test read_reports_labelling --test reports_thread_warning --test fd_labeller_tally`
     - `cargo test -p switchboard-cli --test reports_labelling_cli --test waiting_reports_cli`
     - `cd app && npx vitest run src/views/ReportsLabelling.test.tsx src/views/Reports.test.tsx src/views/ReportsWarning.test.tsx`
     - `tools/ci.sh rust && tools/ci.sh app && tools/ci.sh face && tools/ci.sh lint`
   - **Done when:** All 16 clauses in `roadmap/briefs/labeller-no-thread.md` pass: threadless & failed asks write `<data>/labelling-costs.jsonl`; threaded asks write only to `<data>/threads/`; dry runs write nothing; Reports aggregates the `labelling` row and surfaces damaged-file warnings across GUI, CLI, and MCP.

#### Wave 15 — Accurate Snapshot Warnings, Restore Re-Check, Bug Repo URL & Confirm Lock Scope

##### Unit 15.1 — `cap-open-only` (`#605`)
1. **Wave ID, Goal & Dependencies**
   - **Wave:** 15 | **Node:** `cap-open-only` | **Issue:** `#605` | **Feature:** `feature:github` (`GH-1`)
   - **Prerequisites (`after`):** `partial-warnings` (`#580`, merged) — **UNBLOCKED**
   - **Target Tier:** `medium` → `Gemini Helium (High)` (self-contained enough for local `Qwen4-35B-A3B`)
   - **Goal:** Mark a snapshot's `partial` list for `issues` or `pulls` only when at least one `OPEN` issue or `OPEN` PR was omitted by the GraphQL cap, eliminating permanent warnings caused solely by closed history.
2. **Exact Code Locations**
   - **Edit:** `crates/core/src/github/poll.rs` — `REPO_QUERY` (right after `isArchived`) and `fn cut_short(answer: &Value) -> Vec<String>`.
   - **Edit:** `crates/core/src/github/snapshot.rs` — update doc comment on `RepoSnapshot::partial`.
   - **Edit:** `SPEC.md` — `GH-1` row first cell: replace `a read cut short at one of these marks the snapshot partial, and each view names the repo and the cap.` with `a read that left out an open issue or an open PR, or stopped at the label or milestone cap, marks the snapshot partial, and each view names the repo and the cap; closed issues and PRs left out raise no warning.` (<= 800 chars, no `#N`).
   - **Create test:** `crates/core/tests/gh_partial_open.rs`.
   - **Edit `docs/code-map.md`:** Update `crates/core/src/github/poll.rs` and `crates/core/src/github/snapshot.rs` entry lines (`<= 400` bytes, no `#N`) to note open-only partial caps for issues and PRs.
3. **Concrete Specification**
   - In `REPO_QUERY`, add two lines immediately after `isArchived`:
     `openIssueCount: issues(states: [OPEN]) { totalCount }`
     `openPullCount: pullRequests(states: [OPEN]) { totalCount }`
     Keep `pageInfo { hasNextPage }` exactly three times (`labels`, `milestones`, `pullRequests`; `issues` already has it).
   - In `cut_short(answer)`:
     - `issues` is pushed iff `has_next(answer, "/issues/pageInfo/hasNextPage")` is `true` AND (`answer.pointer("/openIssueCount/totalCount").and_then(Value::as_u64)` is `None` OR `open_nodes(answer, "/issues/nodes") < total_open_issues`).
     - `pulls` is pushed iff `has_next(answer, "/pullRequests/pageInfo/hasNextPage")` is `true` AND (`answer.pointer("/openPullCount/totalCount").and_then(Value::as_u64)` is `None` OR `open_nodes(answer, "/pullRequests/nodes") < total_open_pulls`), where an open node has `node.get("state").and_then(Value::as_str) == Some("OPEN")` (case-insensitive check `.eq_ignore_ascii_case("OPEN")` only if existing parser normalizes later; in raw GraphQL JSON `state` is `"OPEN"`).
     - `labels` and `milestones` still push whenever `hasNextPage` is `true`. Preserve output order `["issues", "labels", "milestones", "pulls"]`.
4. **Do-Not-Touch Guardrails**
   - Do NOT edit `crates/core/src/read/mod.rs`.
   - Locked tests (must pass unedited): `gh_partial.rs`, `gh_parse_repo.rs`, `gh_poll_paging.rs`, `gh_poll_tick.rs`, `auto_merge_pass.rs`.
5. **Exact Fast Verification Commands & Done Criteria**
   - Scoped checks:
     - `cargo test -p switchboard-core --test gh_partial_open --test gh_partial --test gh_parse_repo --test gh_poll_paging`
     - `tools/ci.sh rust && tools/ci.sh lint`
   - **Done when:** `hasNextPage: true` with all `OPEN` issues/PRs present yields empty `partial`; missing >=1 `OPEN` issue/PR yields `"issues"`/`"pulls"`; legacy fixtures without `*Count` preserve prior `hasNextPage` behavior.

##### Unit 15.2 — `held-restore-check` (`#606`)
1. **Wave ID, Goal & Dependencies**
   - **Wave:** 15 | **Node:** `held-restore-check` | **Issue:** `#606` | **Feature:** `feature:backup` (`BAK-3`)
   - **Prerequisites (`after`):** `none` — **UNBLOCKED** (run before `confirm-lock-scope` if sharing `confirm.rs`, though `confirm.rs` stores `Made` directly)
   - **Target Tier:** `medium` → `Gemini Helium (High)`
   - **Goal:** Re-run `read_backup(dir)?` on the second (`Pass::Held`) step of a two-step restore (both over-live and into-new) and refuse before any push/queue/close if the backup's `taken_at` changed since the first confirm.
2. **Exact Code Locations**
   - **Edit:** `crates/core/src/backup.rs` — add `#[serde(default, skip_serializing_if = "String::is_empty")] pub taken_at: String` to `Made`; populate `taken_at: backup.manifest.taken_at.clone()` on every `Pass::Whole` return; validate `read_backup(dir)?` and `made.taken_at` at the start of `restore_held_over_live_from` and the `Pass::Held(made)` arm of `restore_to_new_marked_from`.
   - **Inspect (no edit needed if `Made` passes through unchanged):** `crates/core/src/confirm.rs` (`HeldRecords` serializes `Made` directly).
   - **Create test:** `crates/core/tests/restore_held_check.rs`.
   - **Edit `docs/code-map.md`:** Update `crates/core/src/backup.rs` entry line (`<= 400` bytes, no `#N`) to mention held restores re-check the backup's `taken_at`.
3. **Concrete Specification**
   - When `Pass::Held(made)` runs: call `let backup = read_backup(dir)?;` BEFORE any Git push, issue close, or `ghq` queue call.
   - If `!made.taken_at.is_empty() && made.taken_at != backup.manifest.taken_at`, return `Err(CoreError::Refused(format!("restore {}: the backup changed since the first confirm (taken {}, now {}); drop this request and ask for the restore again", backup.manifest.repo, made.taken_at, backup.manifest.taken_at)))`.
   - Legacy records with `made.taken_at.is_empty()` still run `read_backup(dir)?` and proceed if valid.
4. **Do-Not-Touch Guardrails**
   - Locked tests (must pass unedited): `restore_issues.rs`, `restore_history.rs`, `confirm_reread.rs`, `confirm_guarded.rs`.
5. **Exact Fast Verification Commands & Done Criteria**
   - Scoped checks:
     - `cargo test -p switchboard-core --test restore_held_check --test restore_issues --test restore_history --test confirm_guarded`
     - `tools/ci.sh rust`
   - **Done when:** Whole pass populates `Made.taken_at`; unchanged held pass succeeds; replaced `taken_at` refuses with exact text and zero queue calls; corrupted backup fails `read_backup` on both over-live and into-new held passes; empty `taken_at` back-compat works.

##### Unit 15.3 — `bare-ledger-id` (`#607`)
1. **Wave ID, Goal & Dependencies**
   - **Wave:** 15 | **Node:** `bare-ledger-id` | **Issue:** `#607` | **Feature:** `feature:sky` (`SKY-4`)
   - **Prerequisites (`after`):** `read-star` (`#551`, merged) — **UNBLOCKED**
   - **Target Tier:** `medium` → `Gemini Helium (High)` (or local `Qwen4-35B-A3B`)
   - **Goal:** When an in-flight fleet ledger job uses an ownerless id (`good#2`) and two or more watched repos end in `/good`, mark neither repo's star and emit a structured `Warning` in `read::sky`, `read::constellation`, and `read::star`.
2. **Exact Code Locations**
   - **Edit:** `crates/core/src/sky/jobs.rs` — update `star_of` so bare `<name>` matching `>= 2` entries in `repos` returns `None`; add `pub fn ambiguous_ids(events: &[Value], repos: &[String]) -> Vec<String>`.
   - **Edit:** `crates/core/src/read/mod.rs` — add `pub fn ambiguous_warning(id: &str) -> Warning`.
   - **Edit:** `crates/core/src/read/sky.rs` — in `load`, when snapshots exist and ledger events read, append `ambiguous_warning(&id)` for each `jobs::ambiguous_ids(&events, &repos)`.
   - **Edit:** `crates/core/src/read/star.rs` — in `load`, when ledger events read, append `ambiguous_warning(&id)` for each ambiguous id whose bare repo name and issue number match the queried star.
   - **Create test:** `crates/core/tests/sky_jobs_ambiguous.rs`.
   - **Edit `docs/code-map.md`:** Update `crates/core/src/sky/jobs.rs`, `crates/core/src/read/mod.rs`, `crates/core/src/read/sky.rs`, and `crates/core/src/read/star.rs` entry lines (`<= 400` bytes, no `#N`).
3. **Concrete Specification**
   - `ambiguous_warning(id)` returns `Warning { file: id.to_string(), reason: format!("{id}: the ledger names this job's repo without an owner and two repos have that name; the job is marked on neither") }`.
   - `ambiguous_ids(events, repos)` applies `in_flight`'s exact active-job rule (latest `start` without a subsequent `end` on the same machine), keeps raw ids without `/` whose `/<name>` suffix matches `>= 2` repos in `repos`, deduplicates and sorts ascending.
4. **Do-Not-Touch Guardrails**
   - Locked tests (must pass unedited): `sky_jobs.rs`, `read_sky.rs`, `read_star.rs`, `read_constellation.rs`, `sky_model.rs`.
5. **Exact Fast Verification Commands & Done Criteria**
   - Scoped checks:
     - `cargo test -p switchboard-core --test sky_jobs_ambiguous --test sky_jobs --test read_sky --test read_star --test read_constellation`
     - `tools/ci.sh rust`
   - **Done when:** Bare `good#2` across `a/good` + `b/good` marks neither star and emits `ambiguous_warning("good#2")` in `read::sky`, `read::constellation`, and `read::star` (for `#2` only, not `#3`); qualified `a/good#2` and single-owner `good#2` mark normally with no warning.

##### Unit 15.4 — `banner-warnings` (`#608`)
1. **Wave ID, Goal & Dependencies**
   - **Wave:** 15 | **Node:** `banner-warnings` | **Issue:** `#608` | **Feature:** `feature:shell` (`CORE-2`)
   - **Prerequisites (`after`):** `read-errors` (`#554`, merged) — **UNBLOCKED** (sequence before `confirm-lock-scope` on `app/src-tauri/src/commands.rs`)
   - **Target Tier:** `medium` → `Gemini Helium (High)` (or local `Qwen4-35B-A3B`)
   - **Goal:** Stop repeating snapshot warnings in the top window banner (and stop reading every snapshot on every tab switch) by reading `read::errors::recorded(data)` instead of `read::errors::load(data)` in `fleet_errors_reply`.
2. **Exact Code Locations**
   - **Edit:** `app/src-tauri/src/commands.rs` — update `fleet_errors_reply` (and doc comments on `fleet_errors_reply` and `fleet_errors`) to call `switchboard_core::read::errors::recorded(data)` instead of `read::errors::load(data)`; declare `#[cfg(test)] #[path = "fleet_errors_banner_tests.rs"] mod fleet_errors_banner_tests;` at the bottom of `commands.rs`.
   - **Create test:** `app/src-tauri/src/fleet_errors_banner_tests.rs`.
   - **Edit `docs/code-map.md`:** Update `app/src-tauri/src/commands.rs` entry line if needed (`<= 400` bytes, no `#N`).
3. **Concrete Specification**
   - In `fleet_errors_reply`: when `data` is available and not behind, call `switchboard_core::read::errors::recorded(data)`:
     - `Ok((kept, warnings))` -> return JSON `{ "errors": rows_from(kept.errors), "warnings": warnings }` (only `fleet-errors.jsonl` skipped-line warnings, zero snapshot warnings).
     - `Err(e)` -> `eprintln!("fleet errors: {e}; showing this session's")` and fall back to session log as before.
   - Ensure `grep -c 'read::errors::load' app/src-tauri/src/commands.rs` equals `0`.
4. **Do-Not-Touch Guardrails**
   - Do NOT edit `app/src/App.tsx`, `crates/core/src/read/errors.rs` (CLI/MCP `errors` still use `read::errors::load`), or `app/src-tauri/src/fleet_errors_disk_tests.rs`.
   - Note: `fleet_errors_disk_tests.rs` has test `a_damaged_line_reaches_the_warnings_of_the_fleet_errors_answer` and `a_snapshot_folder_that_cannot_be_listed_leaves_the_kept_errors_listed` — verify all tests in `fleet_errors_disk_tests.rs` pass unedited!
   - Locked tests: `app/src-tauri/src/fleet_errors_disk_tests.rs`, `app/src-tauri/src/commands_tests.rs`, `app/src/AppWarning.test.tsx`.
5. **Exact Fast Verification Commands & Done Criteria**
   - Scoped checks:
     - `cargo test -p switchboard-app fleet_errors_banner_tests`
     - `cargo test -p switchboard-app fleet_errors_disk_tests`
     - `tools/ci.sh app`
   - **Done when:** Corrupt snapshot file or non-directory `<data>/snapshot` produces zero warnings in `fleet_errors_reply`; damaged `fleet-errors.jsonl` line still produces 1 warning; `grep -c 'read::errors::load' app/src-tauri/src/commands.rs` is `0`.

##### Unit 15.5 — `report-bug-repo` (`#609`)
1. **Wave ID, Goal & Dependencies**
   - **Wave:** 15 | **Node:** `report-bug-repo` | **Issue:** `#609` | **Feature:** `feature:shell`
   - **Prerequisites (`after`):** `none` — **UNBLOCKED**
   - **Target Tier:** `easy` → Local `Qwen4-35B-A3B` / `Gemini Helium (High)`
   - **Goal:** Point the window's "Report a bug" button at `https://github.com/iannitram/Switchboard-Universal/issues/new`.
2. **Exact Code Locations**
   - **Edit:** `app/src/report-bug.ts` — change `export const ISSUES_URL = "https://github.com/iannitram/Switchboard-Universal/issues/new";`.
   - **Edit:** `app/src/report-bug.test.ts` — update expected URL in `the URL targets the issue form with the bug label` to `"https://github.com/iannitram/Switchboard-Universal/issues/new"`.
   - **Edit `docs/code-map.md`:** Bump `Updated:` date (and keep `app/src/report-bug.ts` entry line `<= 400` bytes, no `#N`).
3. **Concrete Specification**
   - `buildBugReportUrl("1.2.3", "Budget")` starts with `https://github.com/iannitram/Switchboard-Universal/issues/new?` and keeps existing query params (`labels=bug`, title, body with version and view).
4. **Do-Not-Touch Guardrails**
   - Do NOT edit any other test in `app/src/report-bug.test.ts` or `app/src/App.tsx`.
5. **Exact Fast Verification Commands & Done Criteria**
   - Scoped checks:
     - `cd app && npx vitest run src/report-bug.test.ts`
     - `tools/ci.sh face`
   - **Done when:** `grep -rn 'iannitram/switchboard/' app/src` returns empty and `tools/ci.sh face` passes.

##### Unit 15.6 — `confirm-lock-scope` (`#610`)
1. **Wave ID, Goal & Dependencies**
   - **Wave:** 15 | **Node:** `confirm-lock-scope` | **Issue:** `#610` | **Feature:** `feature:github` (`GH-3`)
   - **Prerequisites (`after`):** `banner-warnings` (`#608`), `window-write-event` (`#574`, merged)
   - **Target Tier:** `hard` → `Gemini Neon (High)`
   - **Goal:** Narrow `AppState.github` mutex acquisition during `confirm_guarded` in the Tauri window so the lock is held ONLY around the post-write `live::after_write` re-read, never across a multi-minute archive or restore push.
2. **Exact Code Locations**
   - **Edit:** `crates/core/src/confirm.rs` — add `pub type Around<'a> = &'a dyn Fn(&mut dyn FnMut() -> Result<(), CoreError>) -> Result<(), CoreError>;`, `pub fn reread_around<'a>(around: Around<'a>, reread: &'a dyn Fn(&str) -> Result<(), CoreError>) -> impl Fn(&str) -> Result<(), CoreError> + 'a`, and `pub fn confirm_into_around(...) -> Result<Done, CoreError>`; delegate `confirm_into` to `confirm_into_around(.., &|reread| reread())`.
   - **Edit:** `app/src-tauri/src/commands.rs` — add `pub fn confirm_guarded_around_at(..., around: switchboard_core::confirm::Around<'_>) -> Result<String, CoreError>`; delegate `confirm_guarded_into_at` to `confirm_guarded_around_at(.., &|reread| reread())`; in `#[tauri::command] pub fn confirm_guarded`, remove the outer `state.github.lock()` and pass `&|reread| { let _held = state.github.lock().unwrap_or_else(|p| p.into_inner()); reread() }` to `confirm_guarded_around_at`.
   - **Create test:** `crates/core/tests/confirm_around.rs`.
   - **Edit `docs/code-map.md`:** Update `crates/core/src/confirm.rs` and `app/src-tauri/src/commands.rs` entry lines (`<= 400` bytes, no `#N`; `confirm_guarded` holds the GitHub lock only for the re-read and sends `snapshot`).
3. **Concrete Specification**
   - Event sequence for confirmed archive and confirmed over-live restore (both whole and held passes): `[action, around_enter, reread, around_exit]`.
   - Refused confirms and `into: Some(new_repo)` restores perform no live-repo re-read, so `around` is never entered.
   - If `reread` returns `Err(e)`, `around` releases its guard and propagates `Err(e)` unchanged.
   - Note: check `app/src-tauri/src/snapshot_event_tests.rs` (`the_confirm_command_holds_the_github_lock_and_sends_the_event` — locked test!) to make sure the exact syntax/count `snapshot_event_tests.rs` inspects in `commands.rs` remains satisfied!
4. **Do-Not-Touch Guardrails**
   - Locked tests (must pass unedited!): `crates/core/tests/confirm_reread.rs`, `crates/core/tests/confirm_guarded.rs`, `app/src-tauri/src/confirm_guarded_tests.rs`, `app/src-tauri/src/snapshot_event_tests.rs`.
5. **Exact Fast Verification Commands & Done Criteria**
   - Scoped checks:
     - `cargo test -p switchboard-core --test confirm_around --test confirm_reread --test confirm_guarded`
     - `cargo test -p switchboard-app confirm_guarded_tests`
     - `cargo test -p switchboard-app snapshot_event_tests`
     - `tools/ci.sh rust && tools/ci.sh app`
   - **Done when:** `confirm_around.rs` proves lock scope wraps only the re-read; `grep -c 'state.github.lock' app/src-tauri/src/commands.rs` is unchanged; all 4 locked test suites pass unedited.

#### Wave 16 — Self-Managed Repo Watchlist (`priority.json`) & Bundled CLI in AppImage

##### Unit 16.1 — `priority-write` (`#611`)
1. **Wave ID, Goal & Dependencies**
   - **Wave:** 16 | **Node:** `priority-write` | **Issue:** `#611` | **Feature:** `feature:sky` (`SKY-9`, `GH-1`)
   - **Prerequisites (`after`):** `none` — **UNBLOCKED** (first in Wave 16 priority chain)
   - **Target Tier:** `medium` → `Gemini Neon (High)` / `Gemini Helium (High)`
   - **Goal:** Allow Switchboard core to validate and write `<data>/priority.json` with `"picked": true`, and ensure user-picked lists never go stale after 7 days (`is_stale == false`).
2. **Exact Code Locations**
   - **Edit:** `crates/core/src/sky/priority.rs` — add `pub picked: bool` to `PriorityCopy`; update `parse` and `is_stale`; add `pub fn check_order(order: &[String]) -> Result<(), CoreError>`, `pub fn write(data_dir: &Path, order: &[String], now: UnixSeconds) -> Result<PriorityCopy, CoreError>`, `pub fn read(data_dir: &Path) -> Result<Option<PriorityCopy>, CoreError>`, and private `fn rfc3339(secs: UnixSeconds) -> String`.
   - **Edit struct literals (`picked: false,` only):** `crates/core/tests/sky_priority.rs` (2 literals), `crates/core/tests/waiting_local.rs` (2 literals), `crates/core/tests/sky_model.rs` (1 literal).
   - **Edit:** `SPEC.md` — `SKY-9` row all 3 cells per `roadmap/briefs/priority-write.md` (no `#N`).
   - **Create test:** `crates/core/tests/sky_priority_write.rs`.
   - **Edit `docs/code-map.md`:** Update `crates/core/src/sky/priority.rs` entry line (`<= 400` bytes, no `#N`).
3. **Concrete Specification**
   - `check_order(order)`: each item must have `split_once('/')` with no second `/`, non-empty `owner` and `name`, every char `c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.')`; else `CoreError::Refused(format!("repos: `{entry}` is not owner/name"))`. Duplicate entry -> `CoreError::Refused(format!("repos: `{entry}` is listed twice"))`. Empty slice `&[]` is valid.
   - `write(data_dir, order, now)`: runs `check_order(order)?`, writes `<data_dir>/priority.json` via `state_file::save` with `{"updated_at": rfc3339(now), "order": order, "picked": true}`, returns `PriorityCopy { updated_at: now, order: order.to_vec(), picked: true }`.
   - `is_stale(copy, now)` returns `!copy.picked && now - copy.updated_at > STALE_DAYS * 86_400`.
4. **Do-Not-Touch Guardrails**
   - Do NOT edit `crates/core/src/waiting.rs` or make `backup::rfc3339` public.
   - Locked tests: `sky_priority.rs` (only 2 `picked: false,` lines), `waiting_local.rs` (only 2 `picked: false,` lines), `sky_model.rs` (only 1 `picked: false,` line), `waiting_priority.rs`, `gh_live.rs`.
5. **Exact Fast Verification Commands & Done Criteria**
   - Scoped checks:
     - `cargo test -p switchboard-core --test sky_priority_write --test sky_priority --test waiting_local --test sky_model --test waiting_priority --test gh_live`
     - `tools/ci.sh rust && tools/ci.sh lint`
   - **Done when:** All 11 clauses of `roadmap/briefs/priority-write.md` pass (`1_700_000_000` formats as `"2023-11-14T22:13:20Z"`, picked list is never stale at +30d, malformed/duplicate names refused atomically).

##### Unit 16.2 — `priority-unpick` (`#620`)
1. **Wave ID, Goal & Dependencies**
   - **Wave:** 16 | **Node:** `priority-unpick` | **Issue:** `#620` | **Feature:** `feature:github` (`GH-1`, `SKY-9`)
   - **Prerequisites (`after`):** `priority-write` (`#611`)
   - **Target Tier:** `medium` → `Gemini Neon (High)`
   - **Goal:** Filter `SnapshotStore::load_each` by `sky::priority::watched(data_dir)` when `picked == true` so removed repos stop polling, showing, or backing up weekly while keeping their snapshot/backup files on disk, and provide `github::live::pick` + `taken_off_line` for CLI and Settings saves.
2. **Exact Code Locations**
   - **Edit:** `crates/core/src/sky/priority.rs` — add `pub fn watched(data_dir: &Path) -> Option<Vec<String>>`.
   - **Edit:** `crates/core/src/github/snapshot.rs` — in `SnapshotStore::load_each`, filter `snaps` and `unreadable` by `self.data_dir().and_then(crate::sky::priority::watched)` before sorting.
   - **Edit:** `crates/core/src/github/live.rs` — update `//!` header and `repos` doc comment; add `pub fn pick(data_dir: &Path, order: &[String], now: UnixSeconds) -> Result<Vec<String>, CoreError>` and `pub fn taken_off_line(removed: &[String]) -> Option<String>`.
   - **Edit:** `SPEC.md` — `GH-1` row first cell: after `and keep it as the snapshot.` insert `The repos are the ones I picked (SKY-9); one taken off the list is not read, is left out of every view and pass and is no longer backed up weekly, and its stored snapshot and its backups stay on disk.` (<= 800 chars, no `#N`).
   - **Create test:** `crates/core/tests/sky_priority_unpick.rs`.
   - **Edit `docs/code-map.md`:** Update `crates/core/src/sky/priority.rs`, `crates/core/src/github/snapshot.rs`, and `crates/core/src/github/live.rs` entry lines (`<= 400` bytes, no `#N`).
3. **Concrete Specification**
   - `priority::watched(data_dir)` returns `Ok(Some(copy)) if copy.picked => Some(copy.order)`, else `None` (missing file, parse error, or `picked == false` all return `None`).
   - `live::pick(data_dir, order, now)` snapshots `let before = repos(data_dir).unwrap_or_default();`, calls `priority::write(data_dir, order, now)?;`, and returns `before.into_iter().filter(|r| !order.contains(r)).collect()`.
   - `live::taken_off_line(removed)` returns `None` when `removed.is_empty()`, else `Some(format!("Taken off the list: {}. A repo off the list is no longer read, shown or backed up weekly; its stored data and its backups stay on disk.", removed.join(", ")))`.
4. **Do-Not-Touch Guardrails**
   - Do NOT delete any `.json` snapshot file from disk when unpicking; `SnapshotStore::load(repo)` must still read it directly by name.
   - Locked tests (must pass unedited): `gh_live.rs`, `gh_snapshot_store.rs`, `gh_snapshot_store_review.rs`, `gh_snapshot_unreadable.rs`, `sky_model.rs`, `read_sky.rs`, `read_waiting.rs`, `backup_run.rs`.
5. **Exact Fast Verification Commands & Done Criteria**
   - Scoped checks:
     - `cargo test -p switchboard-core --test sky_priority_unpick --test gh_live --test gh_snapshot_store --test sky_model --test read_sky --test read_waiting --test backup_run`
     - `tools/ci.sh rust && tools/ci.sh lint`
   - **Done when:** All 12 clauses in `roadmap/briefs/priority-unpick.md` pass.

##### Unit 16.3 — `priority-cli` (`#612`)
1. **Wave ID, Goal & Dependencies**
   - **Wave:** 16 | **Node:** `priority-cli` | **Issue:** `#612` | **Feature:** `feature:cli` (`CLI-1`)
   - **Prerequisites (`after`):** `priority-write` (`#611`), `priority-unpick` (`#620`)
   - **Target Tier:** `medium` → `Gemini Helium (High)` / `Gemini Neon (High)`
   - **Goal:** Add `switchboard repos` and `switchboard repos set <owner/name>...` (text + `--json`), refuse `repos set` inside a job worktree, register `repos` and `repos_set` in `faces::REGISTRY`, and reword `refresh`'s empty-repos message.
2. **Exact Code Locations**
   - **Edit:** `crates/cli/src/cli.rs` — add `repos [set <owner/name>...] | ` to `USAGE` right after `queued | `; dispatch `Some("repos") => repos_command(&args, cwd, err)` above any `#[cfg(test)] mod`; reword `refresh_with` empty-repos error from `switchboard: refresh: no repos (no snapshot and no priority copy)` to `switchboard: refresh: no repos to read (none is picked and no snapshot is stored)`.
   - **Edit:** `crates/core/src/faces.rs` — add `row!("repos", READ, None, Some("repos"), None, None, ALL_ROLES, None, None)` and `row!("repos_set", LOCAL, None, Some("repos"), None, None, ALL_ROLES, None, None)` after `queued` (in `priority-settings`, their first `None` becomes `Some("repos_get")` and `Some("repos_save")`).
   - **Edit:** `crates/core/tests/faces_registry.rs` — update CLI words count assertion `25` -> `26` (1 line only).
   - **Create test:** `crates/cli/tests/repos_cli.rs`.
   - **Edit `docs/code-map.md`:** Update `crates/cli/src/cli.rs` and `crates/core/src/faces.rs` entry lines (`<= 400` bytes, no `#N`).
3. **Concrete Specification**
   - `switchboard repos`: reads `sky::priority::read(&data)?`; prints each repo one per line or `No repos are picked.` when `None` or empty; `--json` outputs `{"order": [...], "updated_at": <i64 or null>}`.
   - `switchboard repos set <repo>...`: refuses in `rules::is_job_worktree(cwd)` with `switchboard repos: refused in a job worktree` (exit 1); else calls `github::live::pick(&data, &repos, SystemClock.now())?`. Text mode prints `Watching <n> repo(s).` on stdout plus `taken_off_line` on stdout if `Some`. `--json` mode prints `{"order": [...], "updated_at": <i64>, "taken_off": [...]}` on stdout and prints `taken_off_line` (if `Some`) on stderr.
   - `repos set` with 0 repos or `repos <other>` exits 2 via `usage_failure("repos takes nothing, or set <owner/name>...")`.
4. **Do-Not-Touch Guardrails**
   - Do NOT register an MCP tool for `repos` / `repos_set` (`docs/mcp-tools.md` stays unchanged).
   - Locked tests: `face_parity.rs`, `face_parity_mcp.rs`, `mcp_registry.rs`, `queued_cli.rs`, `faces_registry.rs` (only the word count `25` -> `26`).
5. **Exact Fast Verification Commands & Done Criteria**
   - Scoped checks:
     - `cargo test -p switchboard-cli --test repos_cli --test face_parity_mcp --test mcp_registry`
     - `cargo test -p switchboard-core --test faces_registry --test face_parity`
     - `tools/ci.sh rust && tools/ci.sh lint`
   - **Done when:** All 11 clauses of `roadmap/briefs/priority-cli.md` pass.

##### Unit 16.4 — `priority-settings` (`#613`)
1. **Wave ID, Goal & Dependencies**
   - **Wave:** 16 | **Node:** `priority-settings` | **Issue:** `#613` | **Feature:** `feature:shell` (`CORE-5`, `SKY-9`)
   - **Prerequisites (`after`):** `priority-cli` (`#612`), `priority-unpick` (`#620`)
   - **Target Tier:** `medium` → `Gemini Helium (High)` / `Gemini Neon (High)`
   - **Goal:** Add Tauri commands `repos_get` and `repos_save` and the `<Repos />` picker inside `Settings.tsx` showing watched repos and the `Taken off the list: ...` status note on save.
2. **Exact Code Locations**
   - **Edit:** `app/src-tauri/src/commands.rs` — add `ReposView`, `repos_view`, `save_repos`, `#[tauri::command] pub fn repos_get`, `#[tauri::command] pub fn repos_save`, and declare `#[cfg(test)] #[path = "repos_tests.rs"] mod repos_tests;` at bottom.
   - **Edit:** `app/src-tauri/src/main.rs` — register `commands::repos_get` and `commands::repos_save` in `tauri::generate_handler!` after `commands::settings_save`.
   - **Edit:** `crates/core/src/faces.rs` — set Tauri command names `Some("repos_get")` and `Some("repos_save")` on the `repos` and `repos_set` rows in `REGISTRY`.
   - **Edit:** `crates/core/tests/faces_registry.rs` — update Tauri handler count assertion `22` -> `24` (1 line only).
   - **Create:** `app/src/views/Repos.tsx` (`export function Repos()`), `app/src/views/Repos.test.tsx`, `app/src-tauri/src/repos_tests.rs`.
   - **Edit:** `app/src/views/Settings.tsx` — render `<Repos />` as the last child of the loaded `<section>`.
   - **Edit `docs/code-map.md`:**
     - Add under `### core-settings` right after `app/src/views/Settings.tsx`:
       `` `app/src/views/Repos.tsx` · present · CORE-5, SKY-9: `Repos`, the Settings picker for the repos to watch (`repos_get`, `repos_save`), showing the core's note when a save takes repos off the list. ``
     - Update `app/src/views/Settings.tsx`, `app/src-tauri/src/commands.rs`, `app/src-tauri/src/main.rs` entry lines (`<= 400` bytes, no `#N`).
3. **Concrete Specification**
   - `<Repos />`: calls `call<ReposView>("repos_get")` on mount (if error or `!Array.isArray(ans.order)`, initializes textarea to `""` so existing `Settings.test.tsx` mocks stay green!).
   - Renders `<label>` with text `Repos to watch` associated with `<textarea>`, hint `One owner/name per line, most important first. A repo taken off the list is no longer read, shown or backed up weekly; its stored data and its backups stay on disk.`, button `Save repos` calling `call<ReposView>("repos_save", { order })` with trimmed non-empty lines, `Saved` on success + `{note ? <p role="status" data-part="repos-note">{note}</p> : null}` right under `Saved`, or `role="alert"` error lines on failure keeping typed text and clearing `note`.
4. **Do-Not-Touch Guardrails**
   - Locked tests: `app/src/views/Settings.test.tsx` (must pass unedited!), `crates/core/tests/face_parity.rs`, `crates/cli/tests/face_parity_mcp.rs`.
5. **Exact Fast Verification Commands & Done Criteria**
   - Scoped checks:
     - `cargo test -p switchboard-app repos_tests`
     - `cargo test -p switchboard-core --test faces_registry --test face_parity`
     - `cd app && npx vitest run src/views/Repos.test.tsx src/views/Settings.test.tsx src/code-map.test.ts`
     - `tools/ci.sh rust && tools/ci.sh app && tools/ci.sh face && tools/ci.sh lint`
   - **Done when:** All 10 clauses in `roadmap/briefs/priority-settings.md` pass.

##### Unit 16.5 — `appimage-cli-bundle` (`#614`)
1. **Wave ID, Goal & Dependencies**
   - **Wave:** 16 | **Node:** `appimage-cli-bundle` | **Issue:** `#614` | **Feature:** `feature:shell` (`SHELL-1`)
   - **Prerequisites (`after`):** `none` — **UNBLOCKED**
   - **Target Tier:** `medium` → `Gemini Helium (High)` (or local `Qwen4-35B-A3B`)
   - **Goal:** Build `switchboard-cli` in release mode and bundle `binaries/switchboard` into the Linux AppImage via `app/src-tauri/tauri.appimage.conf.json` without affecting plain `cargo build` or CI.
2. **Exact Code Locations**
   - **Create:** `app/src-tauri/tauri.appimage.conf.json` containing `{ "bundle": { "externalBin": ["binaries/switchboard"] } }`.
   - **Edit:** `.gitignore` — add `/app/src-tauri/binaries/`.
   - **Edit:** `tools/build-appimage.sh` — resolve `target_dir` before `cd app` (using `$(pwd)` for relative `CARGO_TARGET_DIR`), run `step cargo build --release -p switchboard-cli`, `step install -D "$cli_bin" "src-tauri/binaries/switchboard-$triple"`, pass `--config src-tauri/tauri.appimage.conf.json` to `npm run tauri -- build`, and print `CLI inside: usr/bin/switchboard` after finding the AppImage.
   - **Edit:** `tools/test_build_appimage.py` and `tools/test_build_appimage_target.py` (update `DRY_RUN`, add config JSON test, add fake `rustc`/`install` shims and strip inherited `PWD` in `run()` so relative `CARGO_TARGET_DIR` resolves against `cwd`).
   - **Edit `docs/code-map.md`:** Update `tools/build-appimage.sh` entry line (`<= 400` bytes, no `#N`).
3. **Concrete Specification**
   - In `--dry-run` with unset `CARGO_TARGET_DIR`, `triple="<host triple>"` and `cli_bin="../target/release/switchboard"`, producing exact `DRY_RUN` lines:
     `+ cd app`
     `+ npm ci`
     `+ cargo build --release -p switchboard-cli`
     `+ install -D ../target/release/switchboard src-tauri/binaries/switchboard-<host triple>`
     `+ env NO_STRIP=1 APPIMAGE_EXTRACT_AND_RUN=1 npm run tauri -- build --bundles appimage --config src-tauri/tauri.appimage.conf.json`
     `AppImage: target/release/bundle/appimage/ (dry run, nothing built)`
4. **Do-Not-Touch Guardrails**
   - Do NOT edit `app/src-tauri/tauri.conf.json` (plain `cargo test -p switchboard-app` must pass with no `app/src-tauri/binaries/` directory present).
5. **Exact Fast Verification Commands & Done Criteria**
   - Scoped checks:
     - `python3 -I -m unittest discover -s tools -p "test_build_appimage*.py"`
     - `git check-ignore app/src-tauri/binaries/switchboard-x86_64-unknown-linux-gnu`
     - `tools/ci.sh lint && tools/ci.sh app`
   - **Done when:** Dry-run output, `tauri.appimage.conf.json` check, `.gitignore` check, Python tool tests, and `tools/ci.sh app` (without `binaries/`) all pass.

##### Unit 16.6 — `appimage-cli-run` (`#615`)
1. **Wave ID, Goal & Dependencies**
   - **Wave:** 16 | **Node:** `appimage-cli-run` | **Issue:** `#615` | **Feature:** `feature:shell` (`SHELL-1`, `CLI-1`, `MCP-1`)
   - **Prerequisites (`after`):** `appimage-cli-bundle` (`#614`), `priority-settings` (`#613`)
   - **Target Tier:** `medium` → `Gemini Neon (High)`
   - **Goal:** When the Tauri app starts with one or more CLI arguments and a sibling `switchboard` (`switchboard.exe` on Windows) binary exists beside `current_exe()`, execute that binary with inherited stdio and exit with its status code before starting Tauri.
2. **Exact Code Locations**
   - **Edit:** `app/src-tauri/src/commands.rs` — add `pub fn cli_beside(exe: &Path, args: &[String]) -> Option<(PathBuf, Vec<String>)>` and declare `#[cfg(test)] #[path = "cli_beside_tests.rs"] mod cli_beside_tests;` at bottom.
   - **Edit:** `app/src-tauri/src/main.rs` — at the very start of `fn main()`, check `std::env::args().skip(1)` and `std::env::current_exe()` with `commands::cli_beside`; if `Some((path, args))`, spawn `std::process::Command::new(path).args(args).status()` and `std::process::exit(code)`.
   - **Edit:** `tools/arch_lint.py` — add `"app/src-tauri/src/main.rs"` to `SPAWN_ALLOWLIST` (reason: launches the bundled `switchboard` CLI binary beside the AppImage executable when started with arguments, `SHELL-1`).
   - **Edit:** `SPEC.md` — under `## Implementation decisions`, replace `The AppImage bundles both.` with `` The AppImage bundles both: started with arguments it runs the bundled `switchboard` with them (so the same file is the window, the CLI and `switchboard mcp`). ``
   - **Create test:** `app/src-tauri/src/cli_beside_tests.rs`.
   - **Edit `docs/code-map.md`:** Update `app/src-tauri/src/commands.rs`, `app/src-tauri/src/main.rs`, and `tools/arch_lint.py` entry lines (`<= 400` bytes, no `#N`).
3. **Concrete Specification**
   - `cli_beside(exe, args)`: returns `None` if `args.is_empty()`; resolves `let name = if cfg!(windows) { "switchboard.exe" } else { "switchboard" }; let candidate = exe.parent()?.join(name);`; returns `candidate.is_file().then(|| (candidate, args.to_vec()))`.
   - In `main.rs`: on `Err(e)` from `.status()`, print `eprintln!("switchboard: could not start the bundled command line: {e}");` and `std::process::exit(1)`. On `Ok(status)`, `std::process::exit(status.code().unwrap_or(1))`. When `cli_beside` returns `None`, proceed to `tauri::Builder` normally.
4. **Do-Not-Touch Guardrails**
   - Locked tests: `app/src-tauri/src/commands_tests.rs`, `crates/core/tests/faces_registry.rs`, `tools/test_arch_lint.py`.
5. **Exact Fast Verification Commands & Done Criteria**
   - Scoped checks:
     - `cargo test -p switchboard-app cli_beside_tests`
     - `tools/ci.sh app && tools/ci.sh lint`
   - **Done when:** `cli_beside_tests` passes (empty args -> `None`, missing sibling -> `None`, present sibling -> `Some((path, args))`), `tools/arch_lint.py` passes with `app/src-tauri/src/main.rs` in `SPAWN_ALLOWLIST`, and `SPEC.md` matches verbatim.

#### Wave 17 — Release 1.0 Milestone Hygiene

##### Unit 17.1 — `milestone-1-0` (`#616`)
1. **Wave ID, Goal & Dependencies**
   - **Wave:** 17 | **Node:** `milestone-1-0` | **Issue:** `#616` | **Feature:** `feature:core`
   - **Prerequisites (`after`):** `none` (run as final milestone verification across open issues)
   - **Target Tier:** `easy` → Local `Qwen4-35B-A3B` / Coordinator GitHub check
   - **Goal:** Verify every open issue carrying a `release: 1.0` `feature:<id>` label (excluding `after-1.0` parked items) carries the `1.0` milestone on GitHub, and record any updated issue numbers in the closing comment of `#616`.
2. **Exact Code Locations**
   - No repository files modified (`files_allowed: []`). Read `ROADMAP.md`'s `features:` block (`release: 1.0`: `core`, `shell`, `github`, `budget`, `sky`, `reports`, `waiting`, `cli`, `mcp`, `backup`, `it`, `frontdoor`, `autopilot`).
3. **Concrete Specification**
   - Query all open issues on `iannitram/Switchboard-Universal`; ensure every open 1.0 issue carries milestone `1.0` (`milestone: 1`) without altering any `After 1.0` issue's milestone (`#302`, `#333`, `#376`, `#494`, `#503`).
4. **Do-Not-Touch Guardrails**
   - Do NOT modify any file in git (`git status --porcelain` empty for this unit) and do NOT overwrite an existing `After 1.0` milestone.
5. **Exact Fast Verification Commands & Done Criteria**
   - Scoped check:
     - Verify via GitHub issue list / API that zero open `release: 1.0` issues lack a milestone (`no:milestone` count is `0`).
   - **Done when:** Zero open `release: 1.0` issues lack milestone `1.0` and `#616` documents the verified/updated issue numbers.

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
