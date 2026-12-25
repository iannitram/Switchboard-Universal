What: `review_pass` in crates/core/src/autopilot/passes.rs starts one review of a PR that has no verdict and never another, so a PR whose reviewer fixed it (the head moved past the PASS) or that got a commit after its PASS is neither merged nor reviewed again. It now follows `review::next_review` (node `review-rounds`). (1) `JobStarter` gains a provided method `fn carried_over(&mut self, _repo: &str, _pr: &PullRequest) -> bool { false }`. `FleetStarter` implements it as `carried_over_by_patch_id(&self.dev_root.join(<the repo's name after the slash>), pr)` when that folder is a directory, else false; `DryStarter` passes it to `inner`. No test starter needs a change. (2) Add `pub fn review_round_job(repo: &str, pr: u64, issue: u64, rung: Rung, builder: &str, reviewer: &str, round: usize) -> Value`: what `review_fleet_job` builds today, with `review_job(.., round as u8, ..)` as the try, and for a round above 1 the id `review-<name>-<pr>-r<round>` and the title `Review <repo>#<pr> again (closes #<issue>)`. `review_fleet_job` keeps its signature and is round 1. (3) In `review_pass`, for each open PR with the `by:<machine>` label that closes an issue: `key` is `<repo>#<pr>` as today; `rounds` is how many entries of `state.reviews_started` are `key` or start with `<key>@`; `carried` is `starter.carried_over(..)`, asked only when the latest verdict is a `PASS` whose sha is not the head. `next_review(rounds, &pull.verdicts, &pull.head_sha, carried)` then decides: `Nothing` and `CapHit` start nothing (the cap's bug and item are the next node, `ladder-out-bug`); `Start { round }` picks the reviewer as today (the first of `REVIEW_LANES` that is not the builder's and whose `may_spend` is true; none means not now, tried again at the next poll), starts `review_round_job(.., round)` with `review_brief(.., &pull.head_sha)`, and records `key` for round 1 or `<key>@<round>` for a later round. The rung is `first_rung(size)` in both rounds. The old condition `!pull.verdicts.is_empty() || state.reviews_started.contains(&key)` goes: `next_review` covers it. (4) SPEC.md, the AUTO-3 row only. Its first cell becomes exactly: `WHEN this machine's satellite opens a PR, THE CORE SHALL start its R25 review at once, not waiting for CI: a reviewer at the builder's size on another service, given the diff and the issue, fixes in-scope gaps itself on the PR branch, marks the fix and records the builder's model failed. A PR gets at most 2 reviews, each started only after the budget gate says yes: the second starts when the first left no PASS for the head (its fix moved the head, or a commit came after its PASS that is not carried over by patch-id). A FAIL without a fix (a design question or my decision) and a PR with no PASS on its head after 2 reviews go to Waiting on you. Another machine's satellite reviews its own PRs; the core reviews one only by the Project Manager's rule: no PASS on its head, no review in flight.` Its "Done looks like" cell becomes `No PR goes back to its builder; no PR is reviewed more than twice; a PR with a PASS on its head is never reviewed again.` and its check cell `Core test of the round rule (none, round 1, round 2, the cap) and of the review pass: a second review for a moved head, none for a carried-over PASS, none while the budget gate says no, and another machine's PR not reviewed.` No cell goes over 800 characters; write no issue number. Write the tests first in the new file crates/core/tests/auto_review_second.rs; the `FakeStarter`, `pr`, `issue` and `demo` helpers of crates/core/tests/auto_after_poll_review.rs are the model (copy them; that file is locked). A starter in the new file overrides `carried_over` for the carried-over case. Update the `docs/code-map.md` line of each source file you change (find it by file name; line numbers move; a line stays under 400 bytes) and keep the code map tests green.

Where (change only these):
- `crates/core/src/autopilot/passes.rs`
- `crates/core/tests/auto_review_second.rs`
- `SPEC.md`
- `docs/code-map.md`

Locked tests (must pass unedited, except where "What" names an edit):
- `crates/core/tests/auto_after_poll_review.rs`
- `crates/core/tests/auto_merge_pass.rs`
- `crates/core/tests/auto_headless_run.rs`

Size: Medium (Rust and, where a file under `app/` is listed, the face; any platform)

Done when:
1. A PR with one review started and a `PASS` on an older commit than its head starts one more review: its job id ends in `-r2`, its brief names the new head, and `reviews_started` gains `<repo>#<pr>@2`.
2. The same PR on the next poll, with no new verdict, starts none; with a second verdict not a PASS on the head, it starts none (the cap).
3. A stale `PASS` that the starter says is carried over starts none, and the budget gate is not asked.
4. With every review lane's `may_spend` false, no second review starts and nothing is recorded; the next poll asks again.
5. A `FAIL` on the head with `needs_me` true starts none.
6. `review_fleet_job` gives the same job as before; `review_round_job(.., 1)` equals it.
7. SPEC.md's AUTO-3 row reads as `what` gives it, every cell at most 800 characters; no other row changed.
8. `auto_after_poll_review.rs`, `auto_review_ladder.rs`, `auto_review_rounds.rs`, `auto_merge_pass.rs` and `auto_headless_run.rs` pass unedited.
9. Every `verify` command gives its expected result, and the `tools/ci.sh` part for what changed passes; the output is in the PR body.

Verify:
- `cargo test -p switchboard-core --test auto_review_second` (fail-before)
- `tools/ci.sh rust` (pass)
- `tools/ci.sh lint` (pass)

Roadmap node: `roadmap/nodes/review-second-round.json` (wave 13 of `ROADMAP.md`, "Build waves"). Made on 2026-12-25 from the owner's ruling of that day, number 5 and 6, on the `unspecified:` gap `review-ladder and stale-pass`.
