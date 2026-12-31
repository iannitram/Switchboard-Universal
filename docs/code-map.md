# Code map

Updated: 2026-12-31

Each source file has one line of its own, at most 400 bytes and with no issue number: `` `path` · status · one sentence `` saying what the file owns, its Musts (`SPEC.md`) and the few public names a caller uses. An issue that fills a module moves its status from **planned** to **present** in the same PR (RUBRIC). Words are the glossary's (`GLOSSARY.md`).

Status: every module below, including `crates/core/src/workloop/` (`local-only`, after 1.0), is **present**. Each file's line carries its status.

Every source file under `crates/*/src/`, `app/src-tauri/src/`, `app/src/` and `app/scripts/` has its own line; the structural code map tests fail a non-test source file under the `src` paths with no line.

reuses:
- craft-libs: crash-safe atomic file writes and retrying renames through craft-atomic (MIT OR Apache-2.0)
- brocrew: the chat parts, the Waiting on you item, the work report entry and the fixed-report shape (Apache-2.0; our fork is archived, read and copied from only)

modules:
- unit-proof: crates/core/src/unit/proof.rs (present)
- unit-claim: crates/core/src/unit/claim.rs (present)
- unit-job: crates/core/src/unit/job.rs (present)
- unit-land: crates/core/src/unit/land.rs (present)
- unit-land: crates/core/tests/unit_land.rs (present)
- unit-proof: crates/core/src/sky/codemap.rs (present)
- bug-fix: crates/core/src/bug/fix.rs (present)
- bug-fix: crates/core/src/bug/mod.rs (present)
- bug-fix: crates/core/tests/bug_fix.rs (present)
- face-parity: crates/core/src/parity.rs (present)
- faces: crates/core/src/faces.rs (present)
- roadmap-run-live: crates/core/src/runner/roadmap_run.rs (present)
- bug-loop-live: crates/core/src/runner/bug_loop.rs (present)
- run-scoring: crates/core/src/runner/score.rs (present)
- shell-scenes: app/src/scenes.ts (present)
- shell-scenes: app/scripts/scenes.mjs (present)
- craft-atomic: crates/core/src/lock.rs (present)
- quota-lock-backoff: crates/core/src/budget_quota.rs (present)
- fallback-before-output: crates/core/src/frontdoor/adapters.rs (present)
- fallback-before-output: crates/core/src/frontdoor/answer.rs (present)
- mcp-reply-budget: crates/cli/src/mcp.rs (present)
- cli-setup-doctor: crates/cli/src/setup.rs (present)
- cli-setup-doctor: crates/core/src/platform.rs (present)
- roadmap-cli-faces: crates/cli/src/cli_roadmap.rs (present)
- unit-frontier-claim-cli: crates/cli/src/cli_unit.rs (present)
- unit-build-land-cli: crates/cli/src/cli_unit.rs (present)
- bug-loop-cli: crates/cli/src/cli_bug.rs (present)
- runner-waiting-score-cli: crates/cli/src/cli_score.rs (present)
- runner-waiting-score-cli: crates/core/src/fleet.rs (present)
- runner-waiting-score-cli: crates/core/src/runner/engine.rs (present)
- runner-engine-placeholders: crates/core/src/runner/engine.rs (present)
- waiting-answer-approval-cli: crates/core/src/runner/waiting.rs (present)
- waiting-answer-approval-cli: crates/cli/src/cli_score.rs (present)
- score-ledger-improver: crates/core/src/runner/score.rs (present)
- score-ledger-improver: crates/cli/src/cli_score.rs (present)
- fleet-state-lease-tx: crates/core/src/unit/lease.rs (present)
- fleet-state-lease-tx: crates/core/src/unit/mod.rs (present)
- runner-step-status-cli: crates/cli/src/cli_runner.rs (present)
- runner-step-status-cli: crates/cli/src/main.rs (present)
- runner-step-status-cli: crates/cli/src/cli.rs (present)
- workloop-backlog-progress: crates/core/src/workloop/mod.rs (present)
- workloop-backlog-progress: crates/core/src/workloop/backlog.rs (present)
- workloop-backlog-progress: crates/core/src/workloop/progress.rs (present)
- workloop-judge: crates/core/src/workloop/judge.rs (present)
- workloop-handoff: crates/core/src/workloop/handoff.rs (present)
- workloop-packet: crates/core/src/workloop/packet.rs (present)
- workloop-run: crates/core/src/workloop/run.rs (present)
- workloop-readiness-brief: crates/core/src/workloop/readiness.rs (present)
- workloop-symbol-fence: crates/core/src/workloop/symbols.rs (present)
- workloop-qwen-shift-queue: crates/core/src/workloop/queue.rs (present)
- workloop-replay-outer: crates/core/src/workloop/outer.rs (present)
- workloop-cli-faces: crates/cli/src/cli_workloop.rs (present)
- chat-sync-fleet-state: crates/core/src/frontdoor/sync.rs (present)
- loadouts-fleet-routing: crates/core/src/loadouts.rs (present)
- relay-wake-pull: crates/core/src/relay.rs (present)
- webhooks-shared-snapshot: crates/core/src/github/webhooks.rs (present)
- plugins-manifest-registry: crates/core/src/plugins.rs (present)
- platforms-mac-win-seams: crates/core/src/platforms_ext.rs (present)
- fleet-rust-budget-pace: crates/core/src/fleet_native/mod.rs (present)
- fleet-rust-budget-pace: crates/core/src/fleet_native/budget.rs (present)
- fleet-rust-ghq-throttle: crates/core/src/fleet_native/ghq.rs (present)
- fleet-rust-pick-classify: crates/core/src/fleet_native/pick.rs (present)
- plugins-cli-faces: crates/cli/src/cli_plugins.rs (present)
- dashboard-parity-retirement-gate: crates/core/src/dashboard.rs (present)
- gamification-plugin-engine: crates/core/src/gamification.rs (present)
- caldav-vtodo-reader: crates/core/src/caldav.rs (present)
- relay-cli-faces: crates/cli/src/cli_relay.rs (present)
- fleet-native-cli-faces: crates/cli/src/cli_fleet_native.rs (present)
- reports-cost-rollups: crates/core/src/reports_rollup.rs (present)
- it-triage-native-planner: crates/core/src/it_triage.rs (present)
- workloop-sky-readiness-pricing: crates/core/src/workloop/sky_readiness.rs (present)
- fleet-rust-ledger-cards: crates/core/src/fleet_native/ledger.rs (present)
- fleet-native-ghq-ledger-cli: crates/cli/src/cli_fleet_native.rs (present)
- platforms-service-autostart: crates/core/src/platforms_service.rs (present)
- webhooks-incremental-apply: crates/core/src/github/webhooks_apply.rs (present)
- chat-sync-lease-publisher: crates/core/src/frontdoor/sync_lease.rs (present)
- loadouts-heartbeat-publisher: crates/core/src/loadouts_sync.rs (present)
- dashboard-cli-faces: crates/cli/src/cli_dashboard.rs (present)
- fleet-rust-actions-index: crates/core/src/fleet_native/actions.rs (present)
- frontdoor-implicit-weights: crates/core/src/frontdoor/learned_weights.rs (present)
- workloop-prep-locked-checks: crates/core/src/workloop/prep.rs (present)
- waiting-caldav-sync: crates/core/src/caldav_sync.rs (present)
- caldav-cli-faces: crates/cli/src/cli_caldav.rs (present)
- relay-outbox-coalescer: crates/core/src/relay_outbox.rs (present)
- webhooks-backfill-reconciler: crates/core/src/github/webhooks_backfill.rs (present)
- autopilot-review-fix-ladder: crates/core/src/autopilot/review_fix.rs (present)
- gamification-ledger-projector: crates/core/src/gamification_ledger.rs (present)
- quests-cli-faces: crates/cli/src/cli_quests.rs (present)
- fleet-rust-status-monitor: crates/core/src/fleet_native/status.rs (present)
- workloop-wall-clock-policy: crates/core/src/workloop/wall_clock.rs (present)
- relay-outbox-lease-sync: crates/core/src/relay_sync.rs (present)
- platforms-gamemode-memory-probe: crates/core/src/platforms_gamemode.rs (present)
- fleet-native-actions-cli: crates/cli/src/cli_fleet_native.rs (present)
- webhooks-delivery-dedup-sync: crates/core/src/github/webhooks_sync.rs (present)
- workloop-context-trim-refit: crates/core/src/workloop/trim.rs (present)
- it-triage-waiting-bridge: crates/core/src/it_waiting.rs (present)
- workloop-prep-pricing-cli: crates/cli/src/cli_workloop.rs (present)
- webhooks-cli-faces: crates/cli/src/cli_webhooks.rs (present)
- sky-stage-celestial-body: crates/core/src/sky/universe.rs (present)
- sky-priority-galaxy-distance: crates/core/src/sky/galaxy.rs (present)
- sky-project-prompt-panel: crates/core/src/sky/prompt_panel.rs (present)
- sky-universe-cli-faces: crates/cli/src/cli_sky_universe.rs (present)
- fleet-rust-run-picked-lane: crates/core/src/fleet_native/run_lane.rs (present)
- fleet-rust-run-picked-lane: crates/cli/src/cli_fleet_native.rs (present)
- it-triage-live-caller: crates/core/src/it_dispatch.rs (present)
- it-triage-live-caller: crates/cli/src/cli_it_triage.rs (present)
- autopilot-review-step-cli: crates/cli/src/cli_review_ladder.rs (present)
- runner-live-driver-cli: crates/cli/src/cli_workflow.rs (present)
- design-pass-scene-manifest: crates/core/src/design_pass.rs (present)
- design-pass-scene-manifest: crates/cli/src/cli_design_pass.rs (present)
- core-zero-dead-code-gate: crates/core/src/lib.rs (present)
- core-zero-dead-code-gate: crates/core/src/guarded.rs (present)

(The sky reads the `reuses:` block, SKY-6. The code map check reads `modules:`, unit-proof. Ideas taken from projects that are not ours, such as wayfinder-maps' look, are credited in the README, not here.)

## Layout

```
Cargo.toml                    one Rust workspace (core, cli, app/src-tauri)
crates/core/                  switchboard-core: every rule, read and write
  src/{settings,fleet,fleet_errors,abilities,joblog,rules,guarded,platform,platforms_ext,platforms_gamemode,platforms_service,plugins,gamification,gamification_ledger,dashboard,design_pass,caldav,caldav_sync,relay,relay_outbox,relay_sync,loadouts,loadouts_sync,clock,error,lock,state_file,line_file,faces,parity,confirm,renumber,lib}.rs
  src/fleet_native/           actions, budget, ghq, ledger, pick, run_lane, status
  src/github/                 snapshot, transport, poll, live, queue, merge, archive, webhooks, webhooks_apply, webhooks_backfill, webhooks_sync
  src/sky/                    features, layout, drift, chain, codemap, priority, labels, jobs, model, galaxy, prompt_panel, universe
  src/{waiting,reports,reports_rollup,budget,backup,backup_run,it,it_dispatch,it_triage,it_waiting}.rs
  src/read/                   waiting, sky, constellation, star, reports, budget, errors
  src/bug/                    intake, fix, sweep
  src/frontdoor/              router, labeller, learned_weights, adapters, packet, sticky, sync, sync_lease, thread, answer, ask, chat, implicit_log, label_costs, rating_log
  src/autopilot/              review, review_fix, driver, classify, weekly, loops, passes, run
  src/runner/                 spec, engine, state, waiting, roadmap_run, bug_loop, score
  src/roadmap/                graph, units, drift
  src/unit/                   proof, frontier, claim, lease, job, land
  src/workloop/               backlog, run, packet, prep, judge, progress, handoff, readiness, sky_readiness, symbols, queue, outer, wall_clock, trim (`local-only`, after 1.0)
  tests/                      one test file per issue; fixtures/ (fleet stub, recorded answers)
crates/cli/                   the `switchboard` binary: main.rs, cli.rs, cli_frontdoor.rs, mcp.rs, mcp_frontdoor.rs, autopilot.rs
app/                          the React face (Vite): src/App.tsx, src/views/, src/core.ts, src/brocrew/, src/sky/, src/sky3d/
app/src-tauri/                the Tauri shell: thin commands into the core
docs/                         code-map.md, mcp-tools.md (generated by tools/arch_lint.py), work-loop.md, adr/
tools/                        repo checks and CI gate (`ci.sh`, `arch_lint.py`, `check-notices.py`, `build-appimage.sh`; `arch_lint.py` checks `SPAWN_ALLOWLIST` [19 allowlisted files + integration test dirs] and generates `docs/mcp-tools.md`)
.github/workflows/ci.yml      Linux, Mac and Windows
```

How they interlink:

```
 GUI (app/) --invoke--> app/src-tauri/src/commands.rs --+
 CLI (crates/cli/src/cli.rs) ---------------------------+--> switchboard-core --> rules::guard (every write)
 MCP (crates/cli/src/mcp.rs) ---------------------------+         |
                                                                  +--> fleet::FleetBridge --> pipeline repo tools/fleet/fleet.py --json
                                                                  +--> github::poll --> GraphQL / REST (transport) --> snapshot store
                                                                  +--> github::queue --> fleet ghq (creates)     github::merge --> merge_pr.py
                                                                  +--> frontdoor::adapters --> llama-swap, Gemini, DeepSeek, Claude API, ChatGPT
```

The views read only the snapshot and the fleet bridge. No face writes to GitHub or runs a shell command; every write passes `rules::guard`.

## Platforms (R04)

1.0 ships one AppImage for Linux (SteamOS on the Strix Halo computer, Desktop Mode; Game Mode is U1). Mac and Windows build and test the core and the CLI in CI from day one, and every OS difference sits in `crates/core/src/platform.rs`:

| Seam | Linux (1.0) | Mac (`platforms`, After 1.0) | Windows (`platforms`, After 1.0) |
|---|---|---|---|
| Python launcher | `python3 -I` | `python3 -I` | `py -3 -I` |
| Dev root | <dev root> in the home folder | <dev root> in the home folder | <dev root> on the code drive |
| NextCloud folder | <nextcloud root> in the home folder until U7 | <nextcloud root> in the home folder | <nextcloud root> in the user profile |
| Tokens | `gh auth token`; keychain later | Keychain | Credential Manager |
| Loadout probes | the fixed Linux list (IT-1) | empty until `platforms` | empty until `platforms` |
| Bundle | AppImage (WebKit bundled) | dmg | nsis |

The `platforms` feature (After 1.0) fills in the Mac and Windows seams and adds the dmg and nsis bundles.

The face is plain React and has no OS code. Paths are always built with `Path::join`, never with `/`.

## Modules

### core-settings
`crates/core/src/settings.rs` · present · CORE-5: the one settings file (pipeline repo clone, NextCloud backups folder, vault agents folder), read by every module that needs a path; `Settings::missing` names what is unset; `load` and `save` read and write it.

`app/src/views/Settings.tsx` · present · CORE-5, SKY-9: the Settings view (`Settings`), showing the three paths, saving them, and rendering `Repos`.
`app/src/views/Repos.tsx` · present · CORE-5, SKY-9: `Repos`, the Settings picker for the repos to watch (`repos_get`, `repos_save`), showing the core's note when a save takes repos off the list.

### core-fleet
`crates/core/src/fleet.rs` · present · CORE-1, CORE-2, AUTO-1: `FleetBridge` runs `fleet.py <cmd> --json` (`run_json`, `run_status`, and `run_outcome` preserving JSON on non-zero `fleet pick` exits); failures are `FleetError`s, never guessed values; `clean_child_env` scrubs child env.

### core-fleet-errors
`crates/core/src/fleet_errors.rs` · present · CORE-2, IT-2: the recorded fleet errors in `<data>/fleet-errors.jsonl`, the last 50; `record` appends one, `load` reads newest first and counts unreadable lines in `Recorded`.
`crates/core/src/read/errors.rs` · present · CORE-2, IT-2: the errors read model the window, `errors` and MCP share (`load`): the recorded fleet errors and the open IT tickets (`ErrorsAnswer`), with a warning for damaged lines and each snapshot file left out.

### core-abilities
`crates/core/src/abilities.rs` · present · FD-1, FD-3, FD-12: the abilities index from `fleet actions --json`: each action and request kind, its `needs`, and the model per service; `AbilitiesIndex::load_with`, `model`, `FleetModels`.

### core-joblog
`crates/core/src/joblog.rs` · present · CORE-4: one `JobRow` per attempt, from the fleet ledger and the local chat rows; a missing field shows as "not recorded"; `read_all`, `row_from_ledger`; read by reports, the router (FD-4) and budget.

### core-rules
`crates/core/src/rules.rs` · present · CORE-3, CLI-3, MCP-3: the one write guard, same verdict from every face: `guard` (merge, archive, restore over live), `guard_restore_new`, `guard_pool_edit`, `guard_autopilot`, `guard_front_door`; refuses in a job worktree.

`crates/core/src/guarded.rs` · present · CORE-3: the guarded-write sequence for the CLI and MCP (resolve the repo, ask the guard, merge or file in Waiting on you), behind the `GuardedWrites` trait.
`crates/core/src/confirm.rs` · present · CORE-3, BAK-3, GH-3: confirms or drops Waiting archive/restore requests (`guarded_request`, `confirm`, `confirm_into`, `confirm_into_around`, `reread_around`, `confirm_into_reading`, `drop_request`, `drop_requests_for`, `HeldRecords`).

### core-platform
`crates/core/src/platform.rs` · present · The R04 seams (see Platforms above): `current_os`, `python_launcher`, `default_dev_root`, `default_nextcloud_dir`, `loadout_probes`, `TokenStore`.
`crates/core/src/platforms_ext.rs` · present · Mac and Windows extended loadout probes (`extended_loadout_probes`), AppImage/dmg/nsis bundle specs (`bundle_spec_for`), and `R34` owner-approved keychain command specs (`keychain_read_spec`, `keychain_store_spec`).
`crates/core/src/platforms_service.rs` · present · R04: pure-Rust logon autostart descriptor generator (`build_relay_service_spec`, `RelayServiceSpec`) for headless `switchboard relay` across Linux `systemd`, macOS `launchd`, and Windows Task Scheduler.
`crates/core/src/platforms_gamemode.rs` · present · U1, U8: pure-Rust SteamOS Game Mode, Wayland, X11 and headless display classifier (`classify_display_session`) and `llama-swap` co-resident labeller memory planner (`plan_llama_swap_resident_group`).

### core-clock, core-error, core-error-code
`crates/core/src/clock.rs` · present · The injected clock the poll, reading ages and the weekly run tell time by: `Clock`, `SystemClock`, `FixedClock`.

`crates/core/src/error.rs` · present · SHELL-3: `CoreError`, the one error faces see, and the envelope CLI and MCP share: `ErrorBody` with a stable `ErrorCode`, message, retryability, fix and optional reason.

### core-faces
`crates/core/src/faces.rs` · present · The command registry `REGISTRY`: each `CommandSpec` gives a command's `Effect`s and its Tauri, CLI, MCP or `ui_only` faces, with MCP roles, input schema and description.

### core-parity
`crates/core/src/parity.rs` · present · The face parity check: every Tauri command has a CLI or MCP counterpart or a `ui_only` reason; `read_handlers`, `face_calls`, `face_bypasses`, `problems`.

### core-lock
`crates/core/src/lock.rs` · present · BUD-2, CORE-2: one writer at a time for a file, across threads and processes: `FileLock::take` and `take_for`, `held`, `write_whole`, `rename_retrying`; a stale or dead holder's lock is taken over.
`crates/core/src/state_file.rs` · present · State files: `load` (no file gives the default), `save` (whole write through a temp file, trailing newline, takes no lock) and `change` (lock, read, change, write only if it changed).
`crates/core/src/line_file.rs` · present · Line files, one record per line (`read`, `append`, `rewrite`; the calling store takes the lock), shared by threads, bugs, pool edits and threadless labelling costs.

### core-lib
`crates/core/src/lib.rs` · present · The crate root of the one library the GUI, CLI and MCP faces call (zero crate-wide `dead_code` or `unused_variables` suppressions): declares its public modules and re-exports `CoreError`, `ErrorBody` and `ErrorCode`.
`crates/core/src/loadouts.rs` · present · Multi-machine loadout registry (`LoadoutRegistry`, `MachineLoadout`), 3-minute silence eviction (`SILENCE_DROP_SECONDS`), and needs-matched fleet routing (`match_machines_for_needs`).
`crates/core/src/loadouts_sync.rs` · present · Remote loadout hydrator (`hydrate_remote_loadouts`) and 60-second heartbeat tick publisher (`tick_loadout_heartbeat`, `HeartbeatDecision`) with 180-second silence eviction.
`crates/core/src/relay_outbox.rs` · present · Commandless ADR 0001 wake-ping outbox and per-machine burst coalescer (`plan_wake_for_needs`, `RelayOutboxStore`) routed by active `MachineLoadout` needs.
`crates/core/src/relay_sync.rs` · present · Commandless ADR 0001 `fleet-state` wake-outbox publisher (`plan_outbox_wake_edits`, `publish_outbox_wakes`) and target-machine wake consumer (`consume_machine_wake`).
`crates/core/src/relay.rs` · present · ADR 0001 wake-then-pull relay protocol: commandless `WakePing` parser (`parse_wake_ping`), skew/replay `WakeInbox`, and `AbilitiesIndex`-checked job dispatcher (`handle_wake_and_pull`).
`crates/core/src/plugins.rs` · present · Declarative plugin manifest validator (`validate_manifest`, `CORE_VIEWS`) and extension registry (`PluginRegistry`) enforcing `CORE-3`, `MCP-1`/`MCP-2` role gates, and `MCP-3` job-worktree stripping.
`crates/core/src/fleet_native/mod.rs` · present · Pure-Rust native fleet port modules (`actions`, `budget`, `ghq`, `ledger`, `pick`, `run_lane`, `status`) supporting `fleet-rust` without spawning Python subprocesses.
`crates/core/src/fleet_native/budget.rs` · present · Pure-Rust pool budget pace evaluator (`evaluate_pool_pace`, `evaluate_fleet_budget`) with stale suppression, burn-down overrides, and `AUTO-1` exit-75 spend gate (`allow_spend`).
`crates/core/src/fleet_native/ghq.rs` · present · Pure-Rust throttled GitHub create queue (`GhqStore`, `GH-4`) with `FileLock`-guarded keyed deduplication, monotonic spacing, and secondary rate-limit requeue.
`crates/core/src/fleet_native/ledger.rs` · present · Lock-guarded native machine ledger (`NativeLedgerStore`, `record_start`, `record_done`, `read_events`) and collision-free atomic `jobs/done` card persistence (`NativeDoneCard`, `U9`).
`crates/core/src/fleet_native/actions.rs` · present · Pure-Rust native `actions.json` and `config.json` loader (`parse_native_actions`, `load_native_actions_from_root`) and `U12` per-machine live context-window resolver (`parse_live_context_windows`).
`crates/core/src/fleet_native/pick.rs` · present · Pure-Rust fleet job picker (`pick_next_job`, `IT-3` `never_on` and quiet-hours `not_on`) returning exit codes `0`/`3`/`4`/`5`, and `AUTO-9` done-card classifier (`classify_done_card`).
`crates/core/src/fleet_native/run_lane.rs` · present · Pure-Rust pre-picked lane execution resolver (`resolve_picked_lane_run`, `PickedLaneLock`, `PickedLaneDecision`) honouring `fleet pick` lanes while enforcing `IT-3` fences, model parity, and exit-75 brakes.
`crates/core/src/fleet_native/status.rs` · present · Pure-Rust native `fleet status` active in-flight job monitor and stale, silent, or clock-skewed run detector (`inspect_fleet_status`, `ActiveJobHealth`).
`crates/core/src/dashboard.rs` · present · Six-surface legacy dashboard parity auditor (`evaluate_dashboard_parity`) and dated owner-approval retirement gate (`check_retirement_gate`, `INITIAL_PARITY_MACHINE`).
`crates/core/src/design_pass.rs` · present · Stage 8 design-pass PNG scene manifest auditor (`audit_design_pass_scenes`) and `SKY-10` draft validator (`validate_design_pass_draft`) keeping `ready_to_file` gated on explicit owner approval.
`crates/core/src/gamification_ledger.rs` · present · Pure-Rust `RepoSnapshot` and `JobRow` star-closure projector (`project_snapshot_closures`, `evaluate_projected_quests`) feeding `Constellation Quests`.
`crates/core/src/gamification.rs` · present · Declarative `Constellation Quests` plugin manifest (`gamification_manifest`) and deterministic star streak, XP, level, and badge engine (`evaluate_quests`).
`crates/core/src/caldav_sync.rs` · present · WAIT-1 to WAIT-3, U7: CalDAV-to-Waiting item synchronizer (`sync_caldav_items`, `load_waiting_with_caldav`) and completion dispatcher (`complete_caldav_waiting_item`) carrying first-seen times with zero stored credentials.
`crates/core/src/caldav.rs` · present · Pure-Rust RFC 5545 `VTODO` directory reader and locked completion writer (`DirectoryCalDav`, `parse_ics_vtodos`, `mark_ics_vtodo_completed`) implementing `waiting::CalDav` with zero stored credentials (`U7`/`R34`).

### github
`crates/core/src/github/mod.rs` · present · GitHub reads and writes: declares the ten github modules and re-exports the snapshot types.

### github-snapshot
`crates/core/src/github/snapshot.rs` · present · GH-1: `RepoSnapshot` (`partial` lists open-only issue/PR caps) and `SnapshotStore`, one locked JSON file per repo (`save`, `change`, `load`, `load_all`, `load_each`, `data_dir`, `age_minutes`), filtering reads to picked repos when set.

### github-transport
`crates/core/src/github/transport.rs` · present · `GitHubTransport`: GraphQL, REST GET with `If-None-Match` and REST PATCH (`rest_patch`); `HttpTransport` takes its token from `platform::TokenStore`, `Recorded` replays answers in tests.

### github-poll
`crates/core/src/github/poll.rs` · present · GH-1 to GH-3: the 10-minute poll (`Poller::tick`, `SnapshotStore::change`), Refresh (`refresh_all`), ETag skip, `after_write`, paged issues, open-only issue/PR caps in `partial`, PR verdicts (`verdict_in`).
`crates/core/src/github/live.rs` · present · GH-1, GH-3, SKY-9: live poll (`repos`, `pick`, `taken_off_line`, `tick`, `refresh_all`, `after_write`), each read followed by `waiting::record_seen` (WAIT-3).

### github-queue
`crates/core/src/github/queue.rs` · present · GH-4: every create goes through `fleet ghq`: `send`, `send_keyed` (each create's queue key) and `records` (the queue's own record of those items).

### github-merge
`crates/core/src/github/merge.rs` · present · GH-5, AUTO-4: `eligibility`, `merge` through `merge_pr.py` after `rules::guard`, `ready_to_merge`, `merge_passed` and `carried_over_by_patch_id`; a merge re-reads the repo and records when its items were first seen.

### github-archive
`crates/core/src/github/archive.rs` · present · CORE-3: `archive_repo` archives a repo on GitHub with one REST PATCH; nothing is ever deleted.
`crates/core/src/github/webhooks.rs` · present · Pure-Rust SHA-256 and HMAC-SHA256 GitHub webhook verifier (`verify_github_signature`), Funnel path receiver (`WebhookReceiver`), nightly `backfill_due`, and `shared_snapshot_tree_edit`.
`crates/core/src/github/webhooks_backfill.rs` · present · Startup and nightly GitHub webhook backfill reconciler (`reconcile_repo_snapshot`, `run_backfill_batch`) healing drifted `RepoSnapshot`s and emitting `fleet-state` tree edits.
`crates/core/src/github/webhooks_apply.rs` · present · Incremental GitHub webhook payload applier (`apply_webhook_payload`, `WebhookApplyOutcome`) updating `RepoSnapshot` and emitting `shared_snapshot_tree_edit`.
`crates/core/src/github/webhooks_sync.rs` · present · Lock-guarded `X-GitHub-Delivery` replay deduplicator (`WebhookDeliveryStore`) and leased `fleet-state` webhook publisher (`process_and_publish_webhook`).

### sky
`crates/core/src/sky/mod.rs` · present · Constellation: declares the twelve sky modules; everything the Sky view draws is worked out here as pure functions.

### sky-features
`crates/core/src/sky/features.rs` · present · SKY-2, SKY-3, SKY-5: reads ROADMAP.md's `Updated:` date and `features:` block (`parse`) and its Development stages table (`parse_stages`).

### sky-layout
`crates/core/src/sky/layout.rs` · present · SKY-1, SKY-2: where each constellation sits and how big (`place`), and how bright (`brightness`).
`crates/core/src/sky/universe.rs` · present · SKY-1, SKY-2: maps each watched project's lifecycle stage to a deterministic celestial body (`classify_project_celestial_body`, `classify_universe`, `CelestialStage`, `CelestialBody`).
`crates/core/src/sky/galaxy.rs` · present · SKY-1, SKY-9: maps project priority order into radial galaxy orbits around Switchboard (`compute_galaxy_orbits`, `is_galaxy_centre`, `GalaxyRing`).
`crates/core/src/sky/prompt_panel.rs` · present · SKY-8, FD-1: bounded UTF-8 project context prompt packet builder for the Sky prompt panel (`build_project_prompt_packet`, `ProjectPromptPacket`).

### sky-drift
`crates/core/src/sky/drift.rs` · present · SKY-5: drift (`find`): orphan stars, `release: 1.0` dark stars and a roadmap more than `STALE_DAYS` (14) days old.

### sky-chain
`crates/core/src/sky/chain.rs` · present · SKY-3, SKY-7: the blocked-by lines between stars (`edges`) and the longest open chain of them (`longest`).

### sky-codemap
`crates/core/src/sky/codemap.rs` · present · SKY-6 and the code map check: reads this file's `reuses:` block (`reuses`, `is_warning`) and `modules:` block (`modules`); `check_modules` judges a change's files against the `modules:` lines of its node.

### sky-priority
`crates/core/src/sky/priority.rs` · present · SKY-9: `priority.json` (`PriorityCopy`, `parse`, `read`, `write`, `watched`, `check_order`), `age_days`, `age_line`, and `is_stale` (false when `picked`).

### sky-labels
`crates/core/src/sky/labels.rs` · present · SKY-10: the `feature:` label for a design-pass issue (`design_pass_label`) and for an automatic bug (`bug_label`).

### sky-jobs
`crates/core/src/sky/jobs.rs` · present · SKY-4, SKY-8: the fleet jobs in flight from ledger events (`in_flight`, skipping ownerless ids matching two repos, and `ambiguous_ids`).

### sky-model
`crates/core/src/sky/model.rs` · present · SKY-1 to SKY-9: the `SkyModel` the `sky` command answers, assembled from the snapshot store, the priority copy and the jobs in flight (`build`, `load`, `load_with_ledger`); `load` and `load_with_ledger` have only test callers now, the faces read `read::sky::load`.
`crates/core/src/read/sky.rs` · present · SKY-1 to SKY-9: the Sky read model (`load`) for the window, the CLI and MCP: `SkyModel`, printed rows, and warnings for unreadable snapshots, an unreadable ledger, or ambiguous ownerless ledger ids.
`crates/core/src/read/star.rs` · present · SKY-8, MCP-1: the Star read model (`load`) for the CLI and MCP: one issue's facts, closing PR, job in flight, and warnings for unreadable snapshots, an unreadable ledger, or a matching ambiguous ownerless ledger id.
`crates/core/src/read/constellation.rs` · present · MCP-1: the Constellation read model (`load`): one repo's constellation from the Sky model, its warnings, and no-snapshot; a bare name two owners share is refused.

### sky-face
`app/src/views/Sky.tsx` · present · SKY-8: the Sky view (`Sky`): asks the core's `sky` command, then shows the 3D sky or the SVG fallback (or the refusal), what was left out above, with Refresh and backup buttons (`backupLine`).
`app/src/sky/ConstellationView.tsx` · present · SKY-3, SKY-7: the SVG fallback's one constellation zoomed in (`ConstellationView`): milestone rings, feature clusters, stars, blocked-by lines and the lit chain.
`app/src/sky/DriftList.tsx` · present · SKY-5: `DriftList`, the drift items the core sent, each linking to the issue or ROADMAP.md that fixes it.
`app/src/sky/ReuseLines.tsx` · present · SKY-6: the SVG map's dashed line from a project to each one it reuses, amber on a warning (`reuseLines`, `ReuseLines`).
`app/src/sky/RoadmapView.tsx` · present · the Roadmap lens (`RoadmapView`): scrollable columns of selectable stars with blocked-by lines and the picked star's panel.
`app/src/sky/SkyMap.tsx` · present · SKY-1, SKY-2, SKY-9: the flat SVG sky used without WebGL (`SkyMap`): a constellation per repo with drift count, reuse lines and the ages line.
`app/src/sky/StarPanel.tsx` · present · SKY-8: `StarPanel`, one star's labels, size, PR, review verdict, fleet job and GitHub link.
`app/src/sky/chain.ts` · present · SKY-7: `highlightChain`, the stars a focused star waits on and those waiting on it; a cycle ends.
`app/src/sky/geometry.ts` · present · SKY-1, SKY-2, SKY-3: view coordinates for the SVG sky (`project`, `glow`, `RINGS`, `layoutConstellation`).
`app/src/sky/model.ts` · present · SKY-1 to SKY-9: the types of the sky as the core sends it (`SkyModel`, `Constellation`, `Feature`, `Star`); no rules.
`app/src/sky/roadmap.ts` · present · the Roadmap lens's column layout (`layoutRoadmap`, `RoadmapColumn`): dependency layers, then stages, then Unstaged.
`app/src/sky/stars.ts` · present · SKY-4: `starLook`, the opacity of an open or closed star and the pulse of one in flight.
`app/src/sky/roadmap.css` · present · the Roadmap lens's columns, links, stars and side panel.

### sky-layers
`app/src/sky/layers.ts` · present · SKY-3: graph passes on issue numbers, ported from obsidian-wayfinder: `orderWithinLayers` (used by `roadmap.ts`); `dependencyLayers` and `downstreamImpact` have no caller in the face.

### sky-3d
`app/src/sky3d/Sky3D.tsx` · present · SKY-1 to SKY-9: the React overlay on the 3D sky (default export `Sky3D`): buttons, labels, panels, search, lenses, breadcrumb and drift drawer.
`app/src/sky3d/SkyScene.ts` · present · SKY-1, SKY-3 to SKY-8: the three.js renderer (`SkyScene`): the galaxy, each constellation, the camera, and where things are on screen.
`app/src/sky3d/anchor.ts` · present · `anchorPanel`, places the info panel beside its object and inside the view.
`app/src/sky3d/camera.ts` · present · the zoom camera: wheel and pinch factors, easing, entering and leaving a project, label count (`zoneStep`, `zoomToward`).
`app/src/sky3d/galaxy.ts` · present · a seeded per-repo galaxy shape and particles (`galaxyShape`, `galaxyParticles`); only `sky3d.test.ts` imports it.
`app/src/sky3d/labels.ts` · present · which labels show and where, so none overlaps or leaves the view (`placeLabels`, `truncate`, `shortName`, `outsideX`).
`app/src/sky3d/layout.ts` · present · SKY-1, SKY-3: stars inside an opened constellation and camera poses (`layoutInterior`, `fitDistance`, `blendPose`, `RING_NAMES`).
`app/src/sky3d/milkyway.ts` · present · SKY-1: the one spiral galaxy: where each project sits, the `switchboard` black hole, disc and gas particles (`placeSystems`, `isCentre`).
`app/src/sky3d/motion.ts` · present · flight timing and easing; `SkyScene` uses only `easeInOutCubic`, the `Flight` functions are called only by `sky3d.test.ts`.
`app/src/sky3d/nebula.ts` · present · `Nebulae`, each project's baked gas texture, drawn as camera-facing slices.
`app/src/sky3d/optics.ts` · present · pure light maths the scene reads: star colour, brightness, exposure by zoom, nebula stage (`blackbody`, `nebulaStage`).
`app/src/sky3d/physics.ts` · present · SKY-2, SKY-4, SKY-5, SKY-8: how core facts shine (`condensation`, `starPhysics`, `debrisCount`) and the lenses (`LENSES`, `systemFacts`).
`app/src/sky3d/post.ts` · present · the post-processing pass: black hole lensing, bloom, filmic exposure and vignette (`makeOptics`).
`app/src/sky3d/random.ts` · present · seeded randomness, so a repo always draws the same (`seeded`, `gauss`).
`app/src/sky3d/support.ts` · present · whether WebGL and motion are available, and the DEV-only start settings (`hasWebGL`, `prefersReducedMotion`, `devSkyStart`).
`app/src/sky3d/wayfind.ts` · present · feature star figures, the breadcrumb and jump search (`spanningTree`, `breadcrumbs`, `searchSky`).
`app/src/sky3d/wink.ts` · present · the live search filter and how a non-match winks out (`matchSky`, `winkStep`, `winkLook`).
`app/src/sky3d/sky3d.css` · present · the 3D sky's dark look: canvas, labels, panels, drawer and bottom bar.

### bug
`crates/core/src/bug/mod.rs` · present · the bug-loop's two rows: `Bug` (one of `bugs.jsonl`) and `OwnerRow`, the owner table read by `parse_owners`.
`crates/core/src/bug/intake.rs` · present · the intake steps: `scan`, `capture`, `validate`, `owner`, `dedupe`, `link_duplicate`, `issue_text`, `record` and `archive`; private words are refused; `bugs.jsonl` is a line file.
`crates/core/src/bug/fix.rs` · present · chooses a bug, writes its repro and fix jobs, stops and parks it and checks its record (`next`, `job`, `attempts`, `park`, `lesson_check`, `signature_check`, `put_status_row`).
`crates/core/src/bug/sweep.rs` · present · `sweep` searches the sister apps for a bug class's patterns (`Search`) and queues one `sibling-sweep` issue per app with a hit.

### waiting
`crates/core/src/waiting.rs` · present · WAIT-1 to WAIT-3: Waiting on you (`Item`, `Source`, `merge`, `LocalItems`, IT tickets, `priority_items`, `runner_items`, `ladder_out_item`); first-shown times (`record_seen`, `carry_seen`); `oldest_age_minutes`; Claude handoffs, no ask shown (`add_handoff`, `open_handoff`, `handoff_expired`); `tick_caldav` has no caller, only tests call `load`.
`crates/core/src/read/mod.rs` · present · Read models root: `Warning`, `snapshots` (corrupt file and cap warnings, `is_cap_warning`), `ledger_warning` and `ambiguous_warning`.
`crates/core/src/read/waiting.rs` · present · The Waiting on you read model: `load` gives `WaitingAnswer` (items, warnings, the oldest snapshot's age, nothing read) to the window, the CLI and MCP; the snapshot's items keep their seen times (`carry_seen`), expired handoffs are left out, and the runner's open steps are merged in.
`app/src/views/Waiting.tsx` · present · WAIT-1, CORE-3, GH-1: the Waiting on you view (`Waiting`, `WaitingList`), its snapshot age and Refresh line, each item's one action (`act`: a web link opened, a Claude handoff's prompt copied by `openHandoff` or shown to copy by hand, any other link copied) and the confirm or drop step of a guarded request (`guardedRequest`, `shownItem`).

### reports
`crates/core/src/reports.rs` · present · REP-1 to REP-3: fixed reports from done cards, chat threads and threadless labelling (`from_card`, `from_thread`, `from_labelling`, `moves`, `filter`, `load`, `thread_rows_checked`, `thread_rows`).
`crates/core/src/reports_rollup.rs` · present · REP-3: pool spend, project outcome, unverified-check (`is_report_unverified`), and work-tree move rollups (`rollup_reports`, `ReportsRollup`) over filtered job reports.
`crates/core/src/read/reports.rs` · present · REP-1, REP-3: the Reports read model (`load`): reports (with `from_labelling` last) and left-out chat threads or `labelling-costs.jsonl` as `Warning`s (`ReportsRead::warnings`).
`app/src/views/Reports.tsx` · present · REP-1, REP-3: the Reports view (`Reports`), its list (`ReportList`), filter bar (`FilterBar`) and left-out warnings alert (threads and threadless labelling costs).
`app/src/views/WorkTree.tsx` · present · REP-2: `WorkTree`, one report's moves, oldest first.

### budget
`crates/core/src/budget_quota.rs` · present · Shared per-pool quota `FileLock` and atomic `Retry-After` backoff across processes (`with_pool_quota`, `record_retry_after`, `read_backoff`, `parse_retry_after`, `pool_slug`).
`crates/core/src/budget.rs` · present · BUD-1 to BUD-4: pool rows from `fleet budget --json` (`read`, `refresh`, `RefreshTimer`), pool edits to `config.json` with a ledger row in a line file (`save_edit`, `save_pool_edit`, `edit_summary`), and Claude's pool as a reading plus a labelled estimate from local session logs (`with_claude`, `read_with_claude`, `refresh_with_claude`, `BudgetSnapshot`).
`crates/core/src/read/budget.rs` · present · BUD-1, BUD-3, BUD-4: the Budget read model the window, `budget` and MCP share (`load`, `refresh`): the `BudgetSnapshot` with its warnings (`BudgetAnswer`), none of which this read has yet.
`app/src/views/Budget.tsx` · present · BUD-1, BUD-2, BUD-4: the Budget view (`Budget`), its panel of pool rows against the pace line with Claude's estimate (`BudgetPanel`) and the pool editor (`PoolEditor`).

### backup
`crates/core/src/backup.rs` · present · Latest repo backup (BAK-1), overwrite guard (BAK-2) and restore (BAK-3, held pass re-checking `Made::taken_at`): `backup_repo`, `backup_all`, `restore_over_live`, `restore_held_over_live`, `restore_to_new`, `Marks`, `Made`.
`crates/core/src/backup_run.rs` · present · Back up one repo or all as rows for the app and CLI, and the recorded weekly backup, a refusal adding its Waiting on you item (BAK-W, BAK-2, AUTO-5): `run_one`, `run_all`, `record`, `record_outcomes`, `backup_all_recorded`, `repos`, `folder`, `BackupRow`.
`crates/core/src/renumber.rs` · present · Rewrites `#N`, `owner/name#N` and full issue links in restored text to the numbers the issues have now (BAK-3): `renumber`, `renumber_for`, `Refs`, `Now`.

### frontdoor
`crates/core/src/frontdoor/mod.rs` · present · The front door's module list (FD-1): the router is code, not a model, and routes by the abilities index's request kinds.
`crates/core/src/frontdoor/router.rs` · present · Where a message goes (FD-1, FD-3): `route`, `pick_for_kind`, `Route`, `Pick`, `BudgetGate`; `route_with_rows` picks by the FD-4 learned pick (`pick_for_kind_learned`, `sample_size`, `learned_pick`).
`crates/core/src/frontdoor/labeller.rs` · present · Names a message's request kind, rules first, then a local model, then a paid one if local fails (FD-2): `by_rules`, `label`, `SmallLabeller` (`take_spent`: a paid call's `LabelSpent`), `LlamaLabeller`, `PaidLabeller`, `FallbackLabeller`.
`crates/core/src/frontdoor/adapters.rs` · present · One chat adapter per service, none for the Claude subscription (FD-11): `ChatAdapter`, `ChatTransport`, `QwenAdapter`, `DeepSeekAdapter`, `ChatGptAdapter`, `GeminiAdapter`, `ClaudeApiAdapter`, `log_row`.
`crates/core/src/frontdoor/packet.rs` · present · The packet a moving chat carries, and the check on its summary (FD-6, FD-7, FD-8): `Turn`, `Packet`, `build`, `as_prompt`, `checked_summary`, `missing_from_summary`.
`crates/core/src/frontdoor/sticky.rs` · present · What moves a sticky chat, and the rating and implicit-signal rows (FD-5, FD-9, FD-10): `signals`, `open_chat`, `move_signals`, `rating_row`, `implicit_row`, `with_move`, `thumbs_down_counts`.
`crates/core/src/frontdoor/thread.rs` · present · A chat thread as one locked line file (`line_file`) under its handoff id (FD-13): `ThreadStore` (`append_all`, `upsert`, `change`, `turns`, `read`, `list`), `is_turn`.
`crates/core/src/frontdoor/sync.rs` · present · FD-13: deterministic `fleet-state` chat thread JSONL sync (`sync_thread_dir`, `merge_thread_rows`, `fleet_chat_path`) preserving turn order and in-place rating upserts.
`crates/core/src/frontdoor/learned_weights.rs` · present · FD-4, FD-9, U10, U11: configurable implicit-signal weighter (`ImplicitWeightPolicy`, `score_lanes_with_policy`), `SMALL_FIX_LOC` pass-share computer (`compute_reviewer_fix_stats`), and deterministic bounded exploration picker (`pick_with_bounded_exploration`).
`crates/core/src/frontdoor/sync_lease.rs` · present · FD-13: batch local chat thread discovery (`discover_local_thread_ids`), bidirectional reconciliation (`plan_all_threads_sync`), and atomic `LeaseStore` publisher (`publish_threads_with_lease`).
`crates/core/src/frontdoor/rating_log.rs` · present · A thumbs press on an answer, logged as a row in the chat's thread (FD-9): `log_rating`, `rate_turn`, `rating_entry`, `thumbs_from_name`.
`crates/core/src/frontdoor/implicit_log.rs` · present · Implicit chat signals logged in the chat's thread (FD-9): `log_implicit`, `implicit_from_name`.
`crates/core/src/frontdoor/label_costs.rs` · present · FD-2, FD-11: paid labeller calls for asks with no chat thread in `<data>/labelling-costs.jsonl` (`line_file`): `record`, `read`, `row`, `path`.
`crates/core/src/frontdoor/chat.rs` · present · Routes one chat message, holds an open chat on its model, and the local Qwen fallback (FD-1, FD-3, FD-5): `route_in_thread_on`, `qwen_fallback_on`, `live_labeller`, `SnapshotGate`, `claude_label`.
`crates/core/src/frontdoor/answer.rs` · present · Answers, stores or queues a routed turn, adds a Claude handoff to Waiting on you, moves a chat with its packet (summary call gated by `may_spend`, else local Qwen; tallied; FD-3, FD-5, FD-6, FD-7, FD-11, FD-13): `answer_route`, `answer_fallback`, `send_thread_as_job`, `ChatReply` (`summary_note`: no new summary; `handoff_note`: not listed).
`crates/core/src/frontdoor/ask.rs` · present · Front door entry (`ask`, `ask_headless`, `ask_on`, `tally_label`, `send_as_job`, `held_request`; FD-1, FD-4, FD-11, FD-12): routes with ledger and thread rows and logs paid labeller calls on the thread or `label_costs`.
`app/src/views/Chat.tsx` · present · The Chat view: composer, messages, the step that picked, thumbs, Open in Claude (which calls `handoff_opened`), move and queued lines, a held request (FD-1, FD-3, FD-5, FD-6, FD-8, FD-9, FD-12), the unwritten-summary and unlisted-handoff lines: `Chat`, `ChatHandoff`, `ChatHeld`, `moveLine`.

### autopilot
`crates/core/src/autopilot/run.rs` · present · The autopilot's passes as one set of calls for the window, CLI and MCP, with their locks, dry runs and status (AUTO-2 to AUTO-6, AUTO-9): `run_poll_passes`, `Pass`, `PassReport`, `SatelliteSession`, `satellite_dry`, `status`.
`crates/core/src/autopilot/loops.rs` · present · The satellite's loops and lane holds on disk, shared by every process on the machine (AUTO-6): `read`, `update`, `LoopsFile`, `LoopRecord`, `Hold`, `alive`, `process_token`.
`crates/core/src/autopilot/mod.rs` · present · The autopilot's module list and the budget question, `fleet budget allow <lane>` (AUTO-1): `may_spend`.
`crates/core/src/autopilot/classify.rs` · present · Classes a failed job by its done card, through `fleet errors classify` (AUTO-9): `classify`, `from_json`, `FailureClass`.
`crates/core/src/autopilot/driver.rs` · present · The satellite's script loops, at most Qwen plus one service job (AUTO-6, AUTO-9): `tick`, `may_start`, `load_config`, `LaneRunner`, `ChildRunner`, `classify_failed`.
`crates/core/src/autopilot/weekly.rs` · present · When the weekly run is due, which ROADMAPs changed, and this computer's UTC offset (AUTO-2, AUTO-5): `weekly_due`, `roadmap_changed`, `local_utc_offset`.
`crates/core/src/autopilot/passes.rs` · present · The review (rounds, `Capped`, `record_capped`), roadmap, merge and weekly passes and their job starter (AUTO-2 to AUTO-5, AUTO-7, IT-4): `after_poll_with`, `pm_brief`, `with_repo_rules`, `merge_pass`, `weekly_run_with`, `record_refused_merges`, `JobStarter`, `FleetStarter`.
`crates/core/src/autopilot/review_fix.rs` · present · AUTO-3, U9, U11: fix-size review escalation advisor (`evaluate_review_fix_attempt`) honouring `SMALL_FIX_LOC` (30 lines), docs/tests exemptions, and the 2-round `MAX_ROUNDS` cap.
`crates/core/src/autopilot/review.rs` · present · AUTO-3: the round rule (`next_review`, `Next`, at most `MAX_ROUNDS` reviews for a PR), `first_rung`, `review_job`, and R25's escalation ladder `step` driven by `switchboard review-ladder`.

### runner
`crates/core/src/runner/mod.rs` · present · The workflow runner (runner-spec node): declares `spec`, `engine`, `state`, `waiting` and the `roadmap_run`, `bug_loop` and `score` drivers.

`crates/core/src/runner/roadmap_run.rs` · present · `roadmap-run-live`: `drive_unit` and `run_frontier` take ready units through `specs/roadmap-run.json` in dependency order, parking one after `MAX_BUILD_ATTEMPTS` build failures, driven by `switchboard workflow`.

`crates/core/src/runner/bug_loop.rs` · present · `bug-loop-live`: `drive_bug` and `run_end_to_end` (with `BugEnv`, `BugOutcome`) take a bug through `specs/bug-loop.json`, intake then fix and release, driven by `switchboard workflow`.

`crates/core/src/runner/score.rs` · present · `run-scoring`: `score_sample` and `score_sample_into_store` sample finished runs, persist `ScoreRow` ratings to `ratings.jsonl` (`ScoreStore`), propose one spec PR (`SpecProposer`), and raise one owner item.

`crates/core/src/runner/spec.rs` · present · runner-spec node: the workflow document types (`Spec`, `Step`, `Actor`, `Scorer`) and their `load`, `parse` and `Spec::validate`, which run no command; `switchboard spec validate` calls `load`.

`crates/core/src/runner/engine.rs` · present · runner-engine node: `Engine::step` and `step_with_context` substitute `StepContext` placeholders (`interpolate_command`), run pipeline steps via `FleetBridge::run_outcome`, and save `RunState` (`StepReport`, `BasicChecks`).

`crates/core/src/runner/state.rs` · present · runner-engine node: `RunState` (state, failures, pending retry, halt) and `StateStore`, one JSON file per spec and unit, so a restart resumes at the same step.

`crates/core/src/runner/waiting.rs` · present · runner-waiting node: owner steps as `WaitingItem`s kept by `RunnerItems` (`list`, `raise`, `answer`), `OwnerSteps` as `StepRunner`, and `sync_approval_line` updating dated approval lines in `SPEC.md` and `ROADMAP.md`.

### roadmap
`crates/core/src/roadmap/mod.rs` · present · roadmap-graph node: `lint(clone)` checks ROADMAP.md against `roadmap/nodes/` and returns a `LintReport` of `Finding`s (errors and warnings); its face is `switchboard roadmap lint`.

`crates/core/src/roadmap/graph.rs` · present · roadmap-graph node: `parse` reads ROADMAP.md's `nodes:` and `unspecified:` blocks into a `Graph`, `read_spec` reads a node's spec file, and `check` reports the problems by id.

`crates/core/src/roadmap/units.rs` · present · roadmap-units node: pure `plan` (an issue to create for each node with none) and `wire` (the missing blocked-by `Link`s from `after`); no face calls them yet.

`crates/core/src/roadmap/drift.rs` · present · roadmap-drift node: pure `find` gives the `DriftItem`s between ROADMAP.md and the issues (node without unit, unit without node, stale date, fog ready); no face calls it yet.

### unit
`crates/core/src/unit/mod.rs` · present · The steps of one roadmap unit (unit-frontier node): declares `frontier`, `claim`, `lease`, `proof`, `job` and `land`.

`crates/core/src/unit/lease.rs` · present · `fleet-state-lease-tx`: multi-file Git object-tree lease transactions on `fleet-state` (`LeaseStore`, `TreeEdit`, `LeaseOutcome`) with base collision checks and lost-reply token reconciliation.

`crates/core/src/unit/frontier.rs` · present · unit-frontier node: pure `frontier` (open, unclaimed units with every blocker resolved) and `next` over `Inputs`, `EMPTY_EXIT`; called by `runner::roadmap_run`, no face yet.

`crates/core/src/unit/claim.rs` · present · unit-claim node: the claim file on the fleet-state branch as a unit's lock, mirrored to GitHub (`Store` with `existing` and `list`, `Mirror`, `Activity`, `claim`, `release`, `reap`, `reconcile`), driven by `switchboard unit` and `switchboard bug`.

`crates/core/src/unit/job.rs` · present · unit-job node: `read_node`, `build` and `write` make the fleet job and brief of a claimed unit from its node spec, with the code map lines of its entries (`code_map_lines`); no face calls it yet.

`crates/core/src/unit/land.rs` · present · unit-land node: `open_pr` checks the code map, pushes and opens the unit's pull request; `resolve` records the answer, closes the issue and releases the claim (`Git`, `Forge` traits); no face calls it yet.

`crates/core/src/unit/proof.rs` · present · unit-proof node: `red_check` judges a finished run of a unit's test command as a `Verdict`, running nothing itself; no face calls it yet.

### workloop
`crates/core/src/workloop/mod.rs` · present · Work loop root (`local-only`, after 1.0; `docs/work-loop.md`): shared `StarSpec` and `LockedCheck` types and exports across `backlog`, `progress`, `judge`, `handoff`, `packet`, `run`, `readiness`, `sky_readiness`, `symbols`, `queue` and `outer`.
`crates/core/src/workloop/backlog.rs` · present · Dependency-ordered ready stars (`sky::chain`) with locked-check and `files_allowed` readiness gates and at most one active star per repo (`BacklogPlan`, `ReadinessGap`).
`crates/core/src/workloop/progress.rs` · present · Deterministic worktree fingerprint (`hash_worktree`) and two-unchanged-turn stall guard persisted on disk (`StallGuard`, `ProgressVerdict`, `MAX_UNCHANGED_TURNS`).
`crates/core/src/workloop/judge.rs` · present · Three-valued round judge (`CheckValue`: `Good`, `Passed`, `NotGood`, `Unverified`) running every locked check and enforcing `files_allowed` and locked-test immutability (`judge_round`, `RoundJudgment`).
`crates/core/src/workloop/handoff.rs` · present · Harness-written per-turn handoff record (`HandoffRecord`, `HandoffStore`, `DiffStat`, `build_handoff`) persisted on disk from objective diff and check facts plus bounded model closing notes.
`crates/core/src/workloop/packet.rs` · present · Fresh-context catch-up packet builder (`build_catch_up_packet`, `CatchUpPacket`, `PacketError`) sized to a probed window share without trimming the star brief, sharing helpers with `frontdoor::packet`.
`crates/core/src/workloop/run.rs` · present · Per-star work loop state machine (`StarDriver`, `WorkloopCaps`, `StarOutcome`, `ParkReason`) enforcing budget gates, try/round caps, ladder escalation or local-only split, and parked reports.
`crates/core/src/workloop/readiness.rs` · present · Star readiness classifier (`evaluate_readiness`, `ReadinessLevel`), size-capped brief compiler (`compile_brief`) and deterministic ghost split proposer (`propose_ghost_splits`, `GhostSplitStar`).
`crates/core/src/workloop/symbols.rs` · present · Rust and TypeScript exported symbol extractor (`extract_exported_symbols`) and symbol fence verifier (`check_symbol_fence`, `SymbolFence`, `SymbolViolation`) stripping comments and string literals.
`crates/core/src/workloop/queue.rs` · present · Prompt-prefix affinity key (`star_prefix_key`), greedy KV-cache prefix ordering (`order_by_prefix`) and overnight local shift scheduler (`OvernightShiftWindow`, `plan_overnight_shift`).
`crates/core/src/workloop/outer.rs` · present · Dependency-unblocking outer backlog loop (`run_outer_backlog`, `BacklogRunReport`) and deterministic replay bench (`run_replay_bench`, `ReplayFixture`, `classify_outcome_tag`).
`crates/core/src/workloop/prep.rs` · present · Pure-Rust prep-loop node-to-`StarSpec` compiler (`compile_prep_star`, `compile_prep_star_from_repo_root`) enforcing disjoint `files_allowed` and `locked_test_files` fences (`local-only`).
`crates/core/src/workloop/sky_readiness.rs` · present · SKY-7: Sky star readiness badge annotator (`annotate_sky_readiness`, `readiness_badge_color`) and longest blocking chain local-Qwen vs cloud cost estimator (`price_longest_chain`).
`crates/core/src/workloop/wall_clock.rs` · present · Per-star size wall-clock and quiet-output turn timeout policy (`clock_budget_for_size`, `evaluate_turn_clock`) and unverified-check merge blocker (`assess_unverified_merge_gate`).
`crates/core/src/workloop/trim.rs` · present · In-process context overflow limit parser (`parse_overflow_limit_tokens`), UTF-8-safe output cappers, and single-refit transcript trimmer (`trim_transcript_to_budget`).

### it
`crates/core/src/it.rs` · present · IT-1 to IT-4, FD-12: loadout (`read_loadout`, `read_this_machine`), unmet needs and the held job (`unmet`, `held_job`, `send_held_job`), IT tickets (`file_error_tickets`, `open_tickets`), the ladder-out bug (`ladder_out_create`), and `triage_job` called by `it_dispatch`.
`crates/core/src/it_dispatch.rs` · present · IT-2, IT-3, WAIT-1: live IT triage dispatcher (`plan_it_dispatch`, `sync_it_dispatch_waiting`) wiring `it::triage_job`, `it_triage` and `it_waiting` into `switchboard it-triage`.
`crates/core/src/it_triage.rs` · present · IT-2, IT-3: pure-Rust fleet error signature deduplicator (`error_signature`, `plan_it_tickets`) and origin-excluded native `it-triage` job planner (`plan_it_triage_jobs` setting `never_on`).
`crates/core/src/it_waiting.rs` · present · IT-2, IT-3, WAIT-1: native IT triage escalation and `Waiting on you` bridge (`classify_escalations`, `sync_it_triage_waiting`) carrying first-seen timestamps and clearing resolved signatures.
`app/src/views/Loadout.tsx` · present · IT-1: the Loadout view (`Loadout`) and `LoadoutPanel`: what the core read of this machine, with its age, redrawn on each `loadout` event; it runs no probes.

### cli
`crates/cli/src/main.rs` · present · CLI-1 to CLI-3, MCP-1 to MCP-3: the `switchboard` binary's entry: parses UTF-8 args, routes `mcp`, `autopilot`, `setup`/`doctor`, and subcommand modules (`cli_*`), hands other commands to `cli.rs`, and serves MCP.
`crates/cli/src/cli.rs` · present · CLI-1 to CLI-3: `sky`, `star`, `waiting`, `reports`, `errors`, `budget`, `loadout`, `settings`, `queued`, `repos` (`set`), `refresh`, `backup`, `archive`, `restore`, `confirm restore`, `drop`, `merge`, `set_pool_cap`, `pool_edit`, `spec validate`, and `USAGE`.
`crates/cli/src/setup.rs` · present · Transactional `switchboard setup` (MCP client config plan, diff, backup, atomic write, re-read validation and rollback via `platform::mcp_client_paths`) and `switchboard doctor` stdio check.
`crates/cli/src/cli_roadmap.rs` · present · CLI faces for `switchboard roadmap` (`lint`, `units`, `wire` and `drift`) over `roadmap::{lint,graph,units,drift}`, `sky::features` and `SnapshotStore`.
`crates/cli/src/cli_unit.rs` · present · CLI faces for `switchboard unit` (`frontier`, `next`, `claim`, `release`, `job`, `red-check`, `codemap-check`, `open-pr` and `resolve`) over `unit::{frontier,claim,job,proof,land}` and `sky::codemap`.
`crates/cli/src/cli_bug.rs` · present · CLI faces for all fourteen `switchboard bug` subcommands (`scan`, `capture`, `validate`, `owner`, `dedupe`, `record`, `archive`, `next`, `job`, `attempts`, `lesson-check`, `signature-check`, `status-row` and `sweep`).
`crates/cli/src/cli_score.rs` · present · CLI faces for `switchboard waiting` (`list`, `answer` with `sync_approval_line`) and `switchboard score` (`sample` persisted via `ScoreStore`, and `list`).
`crates/cli/src/cli_sky_universe.rs` · present · CLI faces for `switchboard sky-universe` (`bodies`, `orbits` and `prompt-packet`) over `sky::{universe,galaxy,prompt_panel}`.
`crates/cli/src/cli_it_triage.rs` · present · CLI faces for `switchboard it-triage` (`plan` and `sync-waiting`) over `it_dispatch`, `it`, `it_triage` and `it_waiting`, refusing non-dry-run state writes inside a job worktree.
`crates/cli/src/cli_review_ladder.rs` · present · CLI faces for `switchboard review-ladder` (`step`, `advise` and `job`) over `autopilot::review::{step,review_job}` and `autopilot::review_fix` honouring `SMALL_FIX_LOC` (30) and `MAX_ROUNDS` (2).
`crates/cli/src/cli_workflow.rs` · present · CLI faces for `switchboard workflow` (`drive-unit` and `drive-bug`) over `runner::roadmap_run::drive_unit` and `runner::bug_loop::drive_bug`, refusing non-dry-run writes inside a job worktree.
`crates/cli/src/cli_design_pass.rs` · present · CLI faces for `switchboard design-pass` (`manifest` and `draft-issue`) over `design_pass::{audit_design_pass_scenes,validate_design_pass_draft}` enforcing owner-approved Stage 8 gating.
`crates/cli/src/cli_runner.rs` · present · CLI faces for `switchboard spec status` and `switchboard spec step` (with `--dry-run` and `--var` `StepContext` interpolation) over `StateStore`, `RunnerItems`, `OwnerSteps` and `Engine`.
`crates/cli/src/cli_workloop.rs` · present · CLI faces for `switchboard workloop` (`readiness`, `backlog`, `packet`, `replay`, `prep` and `sky-pricing`) over `workloop::{readiness,backlog,queue,packet,outer,prep,sky_readiness}`.
`crates/cli/src/cli_plugins.rs` · present · CLI faces for `switchboard plugins` (`validate` and `list`) over `plugins::{validate_manifest,PluginRegistry}` with `MCP-1` to `MCP-3` role and job-worktree filtering.
`crates/cli/src/cli_relay.rs` · present · CLI faces for `switchboard relay` (`ping-check` and `pull-dry`) over `relay::{parse_wake_ping,WakeInbox,handle_wake_and_pull}` enforcing ADR 0001 commandless wake-then-pull.
`crates/cli/src/cli_fleet_native.rs` · present · CLI faces for `switchboard fleet-native` (`budget`, `allow`, `pick`, `classify`, `ghq-enqueue`, `ghq-claim`, `card-record`, `actions`, `window`, `status` and `run-lane`) over `fleet_native`.
`crates/cli/src/cli_dashboard.rs` · present · CLI faces for `switchboard dashboard` (`parity` and `retire-check`) over `dashboard::{evaluate_dashboard_parity,check_retirement_gate}`.
`crates/cli/src/cli_caldav.rs` · present · CLI faces for `switchboard caldav` (`list` and `complete`) over `DirectoryCalDav` and `caldav_sync`, refusing completion writes inside a job worktree.
`crates/cli/src/cli_quests.rs` · present · CLI faces for `switchboard quests` (`summary` and `badges`) over `gamification` and `gamification_ledger`.
`crates/cli/src/cli_webhooks.rs` · present · CLI faces for `switchboard webhooks` (`verify`, `apply-dry` and `backfill-plan`) over `github::{webhooks,webhooks_apply,webhooks_backfill}`.
`crates/cli/src/cli_frontdoor.rs` · present · CLI-3: the front door commands `ask`, `ask_as_job` and `rate`, each a thin call into the core the Chat view calls; `ask` prints the reply's lines, the summary and handoff notes too.

### mcp
`crates/cli/src/mcp.rs` · present · MCP-1 to MCP-3: JSON-RPC over stdio, the read tools `sky`, `constellation`, `star`, `waiting`, `reports`, `budget` and `errors`, and the role write tools `merge`, `request_archive`, `request_restore`, `drop_request`, `set_pool_cap`, `pool_edit` and `budget_refresh`; guarded writes go through `guarded` via `CoreWrites`; a read note ends its reply.
`crates/cli/src/mcp_frontdoor.rs` · present · MCP-2: the project-manager's front door tools `ask`, `ask_as_job` and `rate`, each a thin call into the core the Chat view calls.
`crates/cli/src/autopilot.rs` · present · MCP-2: the autopilot without the window: the `autopilot` command and the tools `autopilot_status`, `autopilot_pass` and `satellite_tick`, every pass run by the core; other reads pass through, notes too.

### shell
`app/src-tauri/src/main.rs` · present · SHELL-1: the Tauri app's entry: hands over to a bundled `switchboard` CLI beside it when started with arguments (`cli_beside`), else opens the window and starts the background threads.
`app/src-tauri/src/commands.rs` · present · SHELL-1, SHELL-3: Tauri commands into the core (`fleet_errors` via `recorded`, `repos_get`, `repos_save`, `handoff_opened`, `cli_beside`, `confirm_guarded` locking only the post-write re-read); `views` and `budget_refresh` have no caller in the face.
`app/src/WarningLine.tsx` · present · The quiet line at the top of a view, or above the error banner, naming the files a read model left out and, in full, what a read stopped at a cap left out (`isCapWarning`); no element when there are none.
`app/src/App.tsx` · present · SHELL-1, SHELL-3, FD-12: the window (`App`): the view tabs, the settings status line, the error banner with the warning line above it, the Report bug button and the held Chat request.
`app/src/core.ts` · present · SHELL-3: `call`, which turns a Tauri command's answer or error (with its `warnings`) into a `CoreResult`, with `settingsMissing` and `fleetErrors`.
`app/src/ErrorBanner.tsx` · present · SHELL-3: `ErrorBanner`, the newest core or fleet error shown in place with the rest behind a button, and `fromFleetError`.
`app/src/main.tsx` · present · SHELL-1: the face's entry: loads `theme.css` and renders `App`.
`app/src/views/index.ts` · present · SHELL-1: `VIEWS`, the views by tab name in tab order, and the `ViewName` type.
`app/src/views/Empty.tsx` · present · SHELL-1: `Empty`, the "no data yet" state an empty view shows.
`app/src/external-links.ts` · present · opens a link to another site in the system browser, never in the app window (`openExternalLinksInBrowser`, `isExternalLink`).
`app/src/report-bug.ts` · present · the Report bug button's action: a prefilled new issue on this repo holding only the app version and the open view (`reportBug`, `buildBugReportUrl`).
`app/src/theme.css` · present · the app's one look, the Astrolabe rail: its palette as custom properties, its controls and every view's styles.
`app/src/scenes.ts` · present · DEV only: named states of the face, each a view and the core answers it needs, which `seedScene` answers through Tauri's `mockIPC`; used by the tests and the dev server, never a build.
`app/scripts/scenes.mjs` · present · `npm run scenes [-- --only <name>]`: writes a PNG of each scene at two sizes to `app/scenes-out/`, with Playwright's Chromium.
`app/src/dev-fixtures.ts` · present · DEV only: the face's sample data, the answers of the `populated` scene (`POPULATED_ANSWERS`) and the sample Chat turns (`DEV_CHAT_TURNS`).
`app/src/brocrew/AssistantMessage.tsx` · present · SHELL-2: `AssistantMessage`, one Chat answer with the line naming its service, model and router step, lifted from BroCrew.
`app/src/brocrew/UserMessage.tsx` · present · SHELL-2: `UserMessage` and `MessageText`, lifted from BroCrew; its link buttons show only when a `resolveLink` is passed, which only tests do.
`app/src/brocrew/PromptComposer.tsx` · present · SHELL-2: `PromptComposer`, the Chat view's text box and Send, ported from BroCrew.
`app/src/brocrew/ReportEntry.tsx` · present · SHELL-2, REP-1: `ReportEntry`, one report with its five parts, and `reportTime` and `duration`, lifted from BroCrew.
`app/src/brocrew/WaitingItem.tsx` · present · SHELL-2, WAIT-1: `WaitingItem`, one Waiting on you item with its source link and one action, lifted from BroCrew.
`app/src/brocrew/composer-notice.ts` · present · SHELL-2: the `SendBlock` type, why Send cannot go, lifted from BroCrew.
`app/src/brocrew/ipc-types.ts` · present · SHELL-2: the link and file path types the lifted BroCrew helpers import.
`app/src/brocrew/message-links.ts` · present · SHELL-2: BroCrew's message link names and failure words, used by `UserMessage.tsx` (`linkFailureReason`); nothing outside tests calls its `internalLinkStart`.
`app/src/brocrew/message-paths.ts` · present · SHELL-2: BroCrew's file path helpers for messages (`answerFor`, `pressFailedWords`), which nothing outside tests calls.

### tools
`tools/ci.sh` · present · The repository CI gate (`rust`, `app`, `face`, `lint`, or `all`): runs `cargo fmt`, `cargo clippy`, `cargo test`, the Vite build and Vitest suite, Python tool unit tests, notice checks and architecture lints.
`tools/arch_lint.py` · present · Enforces the React face I/O boundary (`invoke` only in `app/src/core.ts`), checks `Command::new` against `SPAWN_ALLOWLIST` (19 allowlisted files plus integration test dirs), and verifies or writes `docs/mcp-tools.md` (`--write-mcp-tools`).
`tools/check-notices.py` · present · SHELL-2: verifies every lifted or ported file under `app/src/brocrew/` carries its Apache-2.0 header and is credited in `NOTICE` and `README.md`.
`tools/build-appimage.sh` · present · SHELL-1: builds the Linux AppImage inside the `craft-build` container (`--dry-run` supported), bundling the `switchboard` CLI binary via `tauri.appimage.conf.json` and honouring `CARGO_TARGET_DIR`.
