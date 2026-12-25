What: My rulings of 2026-12-25: the review ladder is built capped at 2 rounds; a PASS that names an older commit than the PR's head gets one fresh review for the new head; and a review job that ended with no verdict counts as one of the 2 rounds. A round is one review job started for the PR. This node adds the rule as a pure function; the next node calls it. In crates/core/src/autopilot/review.rs add: `pub const MAX_ROUNDS: usize = 2;` `#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum Next { Nothing, Start { round: usize }, CapHit }` `pub fn next_review(rounds: usize, running: bool, verdicts: &[ReviewVerdict], head_sha: &str, carried_over: bool) -> Next` (`ReviewVerdict` is `crate::github::snapshot::ReviewVerdict`; the list is oldest first). `rounds` is how many reviews were started for the PR; `running` is whether the latest of them has not ended yet (the review pass works that out from the job, not from the verdicts; with `rounds` 0 it is false); `carried_over` is whether every commit after the latest PASS is an update from main with the same patch-id. The rule, in this order: (a) `running` is true: `Nothing`. (b) no verdict: `Start { round: 1 }` when `rounds` is 0; otherwise the PR is unsettled (every review so far ended with no verdict). (c) the latest verdict is `PASS`: when its `sha` is `head_sha`, or `carried_over` is true, `Nothing`; else the PR is unsettled. (d) the latest verdict is `FAIL`: when its `sha` is `head_sha` and `needs_me` is true, `Nothing` (it is in Waiting on you already); when its `sha` is `head_sha`, `needs_me` is false and `rounds` is 0, `Nothing`; else the PR is unsettled. (e) any other verdict word: `Nothing`. (f) unsettled: `Start { round: rounds + 1 }` when `rounds < MAX_ROUNDS`, else `CapHit`. The function never counts verdicts against rounds: a round that ended with no verdict leaves fewer verdicts than rounds, and that is not a review still running. Change the `//!` header: replace the paragraph `Only the first try is wired ...` with one saying that `next_review` is the rule the review pass follows (at most `MAX_ROUNDS` reviews for a PR, a review that ended with no verdict being one of them), and that `step`, R25's full ladder, has no caller: the climb to the next size needs the fix's size, which is not recorded. `step`, `first_rung` and the other items stay as they are. Write the tests first in the new file crates/core/tests/auto_review_rounds.rs: one test per case of the rule, building `ReviewVerdict { verdict, sha, needs_me }` by hand. Update the `docs/code-map.md` line of each source file you change (find it by file name; line numbers move; a line stays under 400 bytes) and keep the code map tests green.

Where (change only these):
- `crates/core/src/autopilot/review.rs`
- `crates/core/tests/auto_review_rounds.rs`
- `docs/code-map.md`

Locked tests (must pass unedited, except where "What" names an edit):
- `crates/core/tests/auto_after_poll_review.rs`

Size: Easy (Rust and, where a file under `app/` is listed, the face; any platform)

Done when:
1. `next_review(0, false, &[], "h", false)` is `Start { round: 1 }`; `next_review(1, true, &[], "h", false)` is `Nothing`.
2. No verdict and not running (the reviews ended with no verdict): `Start { round: 2 }` at rounds 1, `CapHit` at rounds 2.
3. Latest `PASS` on `h` with head `h`: `Nothing` for rounds 0, 1 and 2. Latest `PASS` on `old` with head `h`: `Nothing` when carried over; otherwise `Start { round: 1 }` at rounds 0, `Start { round: 2 }` at rounds 1, `CapHit` at rounds 2.
4. Latest `FAIL` on the head with `needs_me` true: `Nothing` at every round count.
5. Latest `FAIL` on the head with `needs_me` false: `Nothing` at rounds 0, `Start { round: 2 }` at rounds 1, `CapHit` at rounds 2.
6. Latest `FAIL` on an older commit: `Start { round: 2 }` at rounds 1, `CapHit` at rounds 2.
7. `running` true gives `Nothing` whatever the verdicts are (none, a stale `PASS`, a `FAIL`). A verdict word other than PASS or FAIL: `Nothing`.
8. Rounds 2, not running, one verdict that is a `PASS` on `old` (the second review ended with no verdict): `CapHit`.
9. `auto_review_ladder.rs` (the tests of `step`) passes unedited.
10. Every `verify` command gives its expected result, and the `tools/ci.sh` part for what changed passes; the output is in the PR body.

Verify:
- `cargo test -p switchboard-core --test auto_review_rounds` (fail-before)
- `tools/ci.sh rust` (pass)

Roadmap node: `roadmap/nodes/review-rounds.json` (wave 13 of `ROADMAP.md`, "Build waves"). Made on 2026-12-25 from the owner's ruling of that day, number 5 (the ladder is capped at 2 rounds) and 6 (a fresh review for a new head), on the `unspecified:` gap `review-ladder and stale-pass`. Changed on 2026-12-25 by the owner's second set of rulings that day, ruling 25 (a review that ended with no verdict counts as a round): `next_review` takes `running` and no longer compares the number of verdicts with the number of rounds.

## Qwen brief
Expectation: the "Done when" list above, item by item.
Code map snippet:
```
`crates/core/src/autopilot/review.rs` · present · R25's review ladder (AUTO-3): `step`, `first_rung`, `review_job`; a review pass starts only the first try, and only tests call `step`.
```
