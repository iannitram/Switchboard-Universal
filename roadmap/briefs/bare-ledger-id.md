What: SKY-4. A ledger id with no owner (`good#2`) when two owners have a repo of that name marks the job on the first owner by name, in the Sky, the Constellation and the Star. My ruling of 2026-12-25: mark neither and add a "Left out" warning. (1) crates/core/src/sky/jobs.rs: `star_of` gives `None` for a bare name that two or more of `repos` end in (`/<name>`), so `in_flight` marks no star for it; a bare name that one repo ends in, or none, is as today. Add `pub fn ambiguous_ids(events: &[Value], repos: &[String]) -> Vec<String>`: the ids, as written in the ledger (`good#2`), of the jobs that are in flight by `in_flight`'s own rule (the last `start` with no `end` after it from the same machine) and whose bare name two or more of `repos` end in; sorted, each once. `in_flight`'s doc comment says a bare name that fits two repos is marked on neither. (2) crates/core/src/read/mod.rs: add `pub fn ambiguous_warning(id: &str) -> Warning` giving `Warning { file: id.to_string(), reason: format!("{id}: the ledger names this job's repo without an owner and two repos have that name; the job is marked on neither") }`. (3) crates/core/src/read/sky.rs, `load`: after the events are read and when there are snapshots, push `ambiguous_warning(&id)` for each of `jobs::ambiguous_ids(&events, &repos)`, `repos` being every snapshot's repo. `read::constellation::load` passes these on already. (4) crates/core/src/read/star.rs, `load`: in the arm where the ledger read, push the same warning for each ambiguous id whose bare name is the asked star's repo name and whose number is the asked number. Write the tests first: new tests in the new file crates/core/tests/sky_jobs_ambiguous.rs for `in_flight` and `ambiguous_ids` (crates/core/tests/sky_jobs.rs is the model for ledger events) and for `read::sky::load` and `read::star::load` over a data folder with two snapshots `a/good` and `b/good` and a ledger file (crates/core/tests/read_sky.rs and read_star.rs are the models). If a locked test in sky_jobs.rs pins the old first-owner answer, stop and say which test. Update the `docs/code-map.md` line of each source file you change (find it by file name; line numbers move; a line stays under 400 bytes) and keep the code map tests green.

Where (change only these):
- `crates/core/src/sky/jobs.rs`
- `crates/core/src/read/mod.rs`
- `crates/core/src/read/sky.rs`
- `crates/core/src/read/star.rs`
- `crates/core/tests/sky_jobs_ambiguous.rs`
- `crates/core/tests/read_star.rs`
- `docs/code-map.md`

Locked tests (must pass unedited, except where "What" names an edit):
- `crates/core/tests/sky_jobs.rs`
- `crates/core/tests/read_sky.rs`
- `crates/core/tests/sky_model.rs`

Size: Medium (Rust and, where a file under `app/` is listed, the face; any platform)

Done when:
1. `in_flight` over a start for `good#2` with repos `a/good` and `b/good` gives no job; with only `a/good` it gives the job on `a/good`, as before.
2. `ambiguous_ids` gives `["good#2"]` for that ledger, and nothing once an `end` for `good#2` follows the start.
3. An id written with its owner (`a/good#2`) is marked on `a/good` and is not ambiguous.
4. `read::sky::load` over the two snapshots and that ledger has one warning whose `file` is `good#2` and whose reason ends `the job is marked on neither`; no star of either repo has a job.
5. `read::star::load` for `a/good` number 2 has that warning and no job; for number 3 it has no such warning.
6. `sky_jobs.rs`, `read_sky.rs` and `sky_model.rs` pass unedited; `read_star.rs` updates `a_bare_ledger_id_two_owners_share_is_on_the_star_the_sky_marks` from `1` to `0` under ruling 11.
7. Every `verify` command gives its expected result, and the `tools/ci.sh` part for what changed passes; the output is in the PR body.

Verify:
- `cargo test -p switchboard-core --test sky_jobs_ambiguous` (fail-before)
- `tools/ci.sh rust` (pass)

Roadmap node: `roadmap/nodes/bare-ledger-id.json` (wave 15 of `ROADMAP.md`, "Build waves"). Made on 2026-12-25 from the owner's ruling of that day, number 11 (mark neither repo, add a "Left out" warning), on the `unspecified:` gap `bare-ledger-id`.

## Qwen brief
- Target tier: medium (`Gemini Helium (High)` / local `Qwen4-35B-A3B`).
- Expectation: the "Done when" list above, item by item (see `ROADMAP.md` "Surgical Wave & Unit Specifications" for full contracts and guardrails).
- Code map snippet:
```
`crates/core/src/sky/jobs.rs` · present · SKY-4, SKY-8: the fleet jobs in flight from ledger events (`in_flight`, skipping ownerless ids matching two repos, and `ambiguous_ids`).
`crates/core/src/read/mod.rs` · present · Read models root: `Warning`, `snapshots` (corrupt file and cap warnings, `is_cap_warning`), `ledger_warning` and `ambiguous_warning`.
```
