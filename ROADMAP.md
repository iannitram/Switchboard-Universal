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

**Current state.** Stages 1 to 7, the `runner` feature, and Waves 1 to 97 are built ahead of stage 8 (the design pass; no face starts a runner before 1.0), and the history is in `CHANGELOG.md`.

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
- sky-stage-celestial-body: Codify project lifecycle stage to celestial body mapping in the Sky universe (feature: sky, type: build, size: medium, kind: pure-fn, after: read-sky)
- sky-priority-galaxy-distance: Map the project priority list into radial distance from the Sky galaxy centre (feature: sky, type: build, size: medium, kind: pure-fn, after: priority-write sky-stage-celestial-body)
- sky-project-prompt-panel: Bounded UTF-8 project context prompt packet builder for the Sky project prompt panel (feature: sky, type: build, size: medium, kind: pure-fn, after: sky-stage-celestial-body workloop-context-trim-refit)
- sky-universe-cli-faces: CLI faces for switchboard sky-universe bodies, orbits and prompt-packet (feature: cli, type: build, size: medium, kind: wiring, after: sky-priority-galaxy-distance sky-project-prompt-panel)
- fleet-rust-run-picked-lane: Pure-Rust picked-lane execution resolver and switchboard fleet-native status and run-lane subcommands (feature: fleet-rust, type: build, size: medium, kind: wiring, after: fleet-rust-status-monitor fleet-native-actions-cli unit-job)
- it-triage-live-caller: Live IT triage dispatcher wiring it::triage_job, it_triage and it_waiting into switchboard it-triage (feature: it, type: build, size: medium, kind: wiring, after: it-triage-waiting-bridge)
- autopilot-review-step-cli: CLI faces for switchboard review-ladder step, advise and job over autopilot::review and review_fix (feature: autopilot, type: build, size: medium, kind: wiring, after: autopilot-review-fix-ladder)
- runner-live-driver-cli: CLI faces for switchboard workflow drive-unit and drive-bug over runner::roadmap_run and runner::bug_loop (feature: runner, type: build, size: medium, kind: wiring, after: runner-step-status-cli roadmap-run-live bug-loop-live)
- design-pass-scene-manifest: Stage 8 design-pass PNG scene manifest auditor, SKY-10 draft validator and switchboard design-pass CLI faces (feature: shell, type: build, size: medium, kind: wiring, after: shell-scenes)
- core-zero-dead-code-gate: Remove crate-wide dead_code and unused_variables suppressions from switchboard-core and lock the roadmap gate (feature: core, type: build, size: medium, kind: wiring, after: it-triage-live-caller autopilot-review-step-cli runner-live-driver-cli design-pass-scene-manifest caldav-cli-faces fleet-rust-run-picked-lane sky-universe-cli-faces)

unspecified:
- design-pass: The stage 8 design pass. My ruling of 2026-12-25 on how it is done: the assistant renders every view with sample data in a browser, takes a screenshot of each and drafts the `design-pass` issues from them; the drafts and the screenshots are shown to me before anything is filed or built. It is the last work before 1.0 and is not a build node until I have seen the drafts (waits on: shell-scenes)

## Build waves

A wave is a set of nodes handed out together. Every node in a wave has its `after` nodes done, or in the same wave and built before it. A node is done when its issue is closed, and a wave is done when all its nodes are. **The next wave is the first one in this table with a node that is not done.**

Waves **1 to 97** are built across the roadmap graph below: Waves 1 to 17 complete the remaining `release: 1.0` units, Waves 18 to 22 land `craft-atomic`, cross-process quota lock/backoff, pre-output chat fallback, 80 KiB MCP reply pagination, and transactional `setup`/`doctor`, Waves 23 to 27 complete the `roadmap-run` and `bug-loop` runner CLI faces, Waves 28 to 32 complete placeholder interpolation, `waiting answer` approval lines, persistent `ratings.jsonl` scoring, multi-file `fleet-state` lease transactions, and `spec status`/`step`, and Waves 33 to 37 implement `crates/core/src/workloop/` (`backlog`, `progress`, `judge`, `handoff`, `packet`, `run`).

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
| 88 | Done | `sky` project lifecycle stage-to-celestial-body classifier (`#333`) | `sky-stage-celestial-body` | completed |
| 89 | Done | `sky` priority-rank radial galaxy distance layout (`#376`) | `sky-priority-galaxy-distance` | completed |
| 90 | Done | `sky` bounded UTF-8 project context prompt panel packet builder (`#302`) | `sky-project-prompt-panel` | completed |
| 91 | Done | `switchboard sky-universe` (`bodies`, `orbits`, `prompt-packet`) CLI faces | `sky-universe-cli-faces` | completed |
| 92 | Done | `fleet-rust` pre-picked lane execution resolver (`run_lane`) and `fleet-native` (`status`, `run-lane`) CLI subcommands | `fleet-rust-run-picked-lane` | completed |
| 93 | Done | `it` live triage dispatcher (`it_dispatch`) and `switchboard it-triage` (`plan`, `sync-waiting`) CLI faces | `it-triage-live-caller` | completed |
| 94 | Done | `autopilot` `switchboard review-ladder` (`step`, `advise`, `job`) CLI faces over `review::step` and `review_fix` | `autopilot-review-step-cli` | completed |
| 95 | Done | `runner` `switchboard workflow` (`drive-unit`, `drive-bug`) CLI faces over `roadmap_run` and `bug_loop` | `runner-live-driver-cli` | completed |
| 96 | Done | `shell` Stage 8 PNG scene manifest auditor, `SKY-10` draft validator, and `switchboard design-pass` CLI faces | `design-pass-scene-manifest` | completed |
| 97 | Done | `core` zero-dead-code gate removing `#![allow(unused_variables, dead_code)]` from `switchboard-core` | `core-zero-dead-code-gate` | completed |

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
