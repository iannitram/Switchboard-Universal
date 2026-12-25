What: IT-4, SKY-10, WAIT-1. When `next_review` answers `CapHit` nothing happens: `it::ladder_out_bug` has no caller. My ruling of 2026-12-25: file a bug on the project's repo with the feature label through the throttled create queue, and a Waiting on you item links to it. (1) crates/core/src/it.rs: add `pub fn ladder_out_title(pr: u64) -> String`, giving `PR <pr> has no PASS after 2 reviews`, and `pub fn ladder_out_create(repo: &str, star_issue: u64, pr: u64, star_labels: &[String]) -> Option<Create>` (`crate::github::queue::Create`): `ladder_out_bug(repo, star_issue, &ladder_out_title(pr), star_labels)` turned into `Create::Issue` with the same repo, title, body and labels and `milestone: None`; `None` when `ladder_out_bug` gives none. `ladder_out_bug` is unchanged. (2) crates/core/src/waiting.rs: `Source` gains the variant `LadderOut { repo: String, pr: u64 }` (doc: a PR with no PASS after its 2 reviews), after `LadderAtFable`. Add `pub fn ladder_out_item(repo: &str, pr: u64, issue: u64, bug_filed: bool, at: UnixSeconds) -> Item`: `what` is `Review <repo>#<pr>`; `why` is `No PASS after 2 reviews. A bug was filed in <repo>.` when `bug_filed`, else `No PASS after 2 reviews. No bug was filed: issue #<issue> does not carry exactly one feature: label.`; `source` is `LadderOut`; `link` is `https://github.com/<repo>/issues?q=is%3Aissue+in%3Atitle+%22PR+<pr>+has+no+PASS+after+2+reviews%22` when `bug_filed` (the bug's number is not known until the queue creates it), else `https://github.com/<repo>/pull/<pr>`; `action` is `Open bug` when `bug_filed`, else `Open PR`; `since` is `at`. (3) crates/core/src/autopilot/passes.rs: `JobStarter` gains the provided method `fn file_issue(&mut self, _create: &Create) -> Result<(), CoreError> { Ok(()) }`; `FleetStarter` implements it as `crate::github::queue::send(&self.fleet, std::slice::from_ref(create)).map(|_| ())`; `DryStarter` keeps the default (a dry run files nothing). Add `#[derive(Debug, Clone, PartialEq, Eq)] pub struct Capped { pub repo: String, pub pr: u64, pub issue: u64, pub bug_filed: bool, pub at: UnixSeconds }` and `pub fn review_pass_capped(snaps, machine, state, starter) -> Result<(Vec<String>, Vec<Capped>), CoreError>` with `review_pass`'s body; `review_pass` keeps its signature and returns the first half. `CapHit` comes the same way when one or both of the 2 reviews ended with no verdict (my ruling of 2026-12-25: such a review counts as a round; node `review-second-round` records it in `state.reviews_ended`), and the bug's title and the item's texts are the same. On `CapHit` for a PR whose key `<repo>#<pr>!cap` is not in `state.reviews_started`: build `ladder_out_create(repo, issue, pr, <the labels of the issue the PR closes, empty when the snapshot lacks it>)`; when it is `Some`, call `starter.file_issue(&create)?` (an error stops the pass, as a budget error does, and nothing is recorded for that PR, so the next poll tries again); then push `<repo>#<pr>!cap` to `state.reviews_started` and a `Capped` with `at: snap.read_at`. `PollOutcome` gains `pub review_capped: Vec<Capped>`; `run_passes` fills it. Add `pub fn record_capped(data_dir: &Path, snaps: &[RepoSnapshot], capped: &[Capped]) -> Result<(), CoreError>`: one `LocalItems::change` that adds `ladder_out_item` for each (an item with the same source keeps its `since`) and removes every `LadderOut` item whose PR is not `open` in `snaps`; with nothing to add or remove it writes nothing. `after_poll_with` calls it after the passes when the run is not a dry run; its error becomes `out.review_error` when that is still `None`. (4) SPEC.md: in the WAIT-1 row replace `PRs whose review ladder reached Fable` with `PRs with no PASS after their 2 reviews (each linked to the bug filed for it) or labelled `review:fable``; the IT-4 row's first cell becomes `WHEN a coding error has run out of ladder (a PR with no PASS on its head after its 2 reviews), THE CORE SHALL file a bug in that project's repo through the create queue, never an IT ticket, with its star's `feature:` label (SKY-10), and link the Waiting on you item to it.` Write no issue number; no cell over 800 characters. Write the tests first in the new file crates/core/tests/auto_ladder_out.rs (helpers as in crates/core/tests/auto_after_poll_review.rs, copied; its starter records what `file_issue` was given). The `Source` enum is matched by name only in crates/core/src/waiting.rs; if the compiler names another match that needs the new variant, stop and say which file. Update the `docs/code-map.md` line of each source file you change (find it by file name; line numbers move; a line stays under 400 bytes) and keep the code map tests green.

Where (change only these):
- `crates/core/src/it.rs`
- `crates/core/src/waiting.rs`
- `crates/core/src/autopilot/passes.rs`
- `crates/core/tests/auto_ladder_out.rs`
- `SPEC.md`
- `docs/code-map.md`

Locked tests (must pass unedited, except where "What" names an edit):
- `crates/core/tests/it_bug.rs`
- `crates/core/tests/auto_after_poll_review.rs`
- `crates/core/tests/waiting_local.rs`
- `crates/core/tests/auto_headless_run.rs`

Size: Hard (Rust and, where a file under `app/` is listed, the face; any platform)

Done when:
1. A PR with two reviews started, two verdicts and no PASS on its head: the starter's `file_issue` gets one `Create::Issue` in the PR's repo, titled `PR <pr> has no PASS after 2 reviews`, labelled `bug` and the star's `feature:` label; `reviews_started` gains `<repo>#<pr>!cap`.
2. The same PR on the next poll files nothing more.
3. A PR whose two reviews both ended with no verdict (`reviews_started` holds the PR's two rounds, `reviews_ended` holds `<repo>#<pr>@1` and `<repo>#<pr>@2`, the snapshot holds no verdict) gets the same one bug, `!cap` key and `Capped` row.
4. When the closed issue has no `feature:` label, or two, nothing is filed and the `Capped` row has `bug_filed: false`; the item's link is the PR and its action `Open PR`.
5. `record_capped` puts one `LadderOut` item in the local Waiting on you list whose link is the issue search for the bug's title; recording the same cap again keeps the item's `since`.
6. A `LadderOut` item whose PR the snapshot shows merged or closed is removed by `record_capped`.
7. A `file_issue` error is the pass's error, and neither the `!cap` key nor an item is recorded.
8. A dry run (`DryStarter`) files nothing and writes no item.
9. SPEC.md's WAIT-1 and IT-4 rows read as `what` says, and no other row changed.
10. `it_bug.rs`, `auto_after_poll_review.rs`, `auto_review_second.rs`, `waiting_local.rs` and `auto_headless_run.rs` pass unedited.
11. Every `verify` command gives its expected result, and the `tools/ci.sh` part for what changed passes; the output is in the PR body.

Verify:
- `cargo test -p switchboard-core --test auto_ladder_out` (fail-before)
- `tools/ci.sh rust` (pass)
- `tools/ci.sh lint` (pass)

Roadmap node: `roadmap/nodes/ladder-out-bug.json` (wave 13 of `ROADMAP.md`, "Build waves"). Made on 2026-12-25 from the owner's ruling of that day, number 22 (file a bug and tell me) and 5 (then a Waiting on you item), on the `unspecified:` gap `it-ladder-bug and review-ladder`. Changed on 2026-12-25 by the owner's second set of rulings that day, ruling 25: the cap is reached the same way when a review ended with no verdict; one expectation added, no text changed.
