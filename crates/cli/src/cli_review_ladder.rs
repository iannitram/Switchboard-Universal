//! CLI faces for `switchboard review-ladder` (`step`, `advise`, and `job`) over
//! [`switchboard_core::autopilot::review`] and [`switchboard_core::autopilot::review_fix`].

use std::process::ExitCode;

use serde_json::{json, Value};
use switchboard_core::autopilot::review::{
    first_rung, next_review, review_job, rung_label, step, Next, Outcome, ReviewState, Rung,
    MAX_ROUNDS, SMALL_FIX_LOC,
};
use switchboard_core::autopilot::review_fix::{
    evaluate_review_fix_attempt, next_checker_rung, rung_name, EscalationDecision,
    ReviewAttemptInput, ReviewFixVerdict,
};
use switchboard_core::error::{ErrorBody, ErrorCode};
use switchboard_core::github::ReviewVerdict;
use switchboard_core::rules::Role;
use switchboard_core::CoreError;

const EXIT_OK: u8 = 0;
const EXIT_FAIL: u8 = 1;
const EXIT_USAGE: u8 = 2;

fn wants_help_or_version(argv: &[String]) -> bool {
    let is_help = argv.first().is_some_and(|a| a == "help");
    let has_flag = argv
        .iter()
        .any(|a| matches!(a.as_str(), "-h" | "--help" | "-V" | "--version"));
    is_help || has_flag
}

fn find_command_index(argv: &[String], target: &str) -> Option<usize> {
    let mut i = 0usize;
    while i < argv.len() {
        let arg = argv[i].as_str();
        if arg == "--json" {
            i += 1;
            continue;
        }
        if arg == "--role" {
            if i + 1 < argv.len() && argv[i + 1] != target && !argv[i + 1].starts_with('-') {
                i += 2;
            } else {
                i += 1;
            }
            continue;
        }
        if arg.starts_with('-') {
            i += 1;
            continue;
        }
        return (arg == target).then_some(i);
    }
    None
}

fn emit_err(json_mode: bool, code: ErrorCode, exit: u8, msg: &str) -> ExitCode {
    if json_mode {
        let body = ErrorBody::new(code, msg.to_string());
        println!("{}", json!({ "error": body }));
    } else {
        eprintln!("{msg}");
    }
    ExitCode::from(exit)
}

fn usage_err(json_mode: bool, msg: &str) -> ExitCode {
    emit_err(json_mode, ErrorCode::Usage, EXIT_USAGE, msg)
}

fn core_err(json_mode: bool, err: &CoreError) -> ExitCode {
    let body = ErrorBody::from(err);
    let msg = format!("switchboard review-ladder: {err}");
    emit_err(json_mode, body.code, EXIT_FAIL, &msg)
}

fn check_role(json_mode: bool, val: &str) -> Option<ExitCode> {
    if val.trim().is_empty() || Role::parse(val.trim()).is_none() {
        let msg = format!("switchboard review-ladder: invalid --role `{val}`");
        return Some(usage_err(json_mode, &msg));
    }
    None
}

fn take_val<'a>(argv: &'a [String], idx: &mut usize, flag: &str) -> Result<&'a str, String> {
    let Some(val) = argv.get(*idx + 1) else {
        let msg = format!("switchboard review-ladder: missing value for {flag}");
        return Err(msg);
    };
    if val.trim().is_empty() || val.starts_with('-') {
        let msg = format!("switchboard review-ladder: missing value for {flag}");
        return Err(msg);
    }
    *idx += 2;
    Ok(val.as_str())
}

fn set_unique<T>(slot: &mut Option<T>, val: T, flag: &str) -> Result<(), String> {
    if slot.replace(val).is_some() {
        let msg = format!("switchboard review-ladder: duplicate {flag}");
        return Err(msg);
    }
    Ok(())
}

fn parse_rung(raw: &str) -> Option<Rung> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "easy" => Some(Rung::Easy),
        "medium" => Some(Rung::Medium),
        "hard" => Some(Rung::Hard),
        "opus" => Some(Rung::Opus),
        "fable" => Some(Rung::Fable),
        _ => None,
    }
}

fn build_state(kind: &str, rung: Rung, try_n: u8) -> Option<ReviewState> {
    match kind.trim().to_ascii_lowercase().as_str() {
        "reviewing" => Some(ReviewState::Reviewing { rung, try_n }),
        "checking_fix" => Some(ReviewState::CheckingFix { rung, try_n }),
        "passed" => Some(ReviewState::Passed),
        "needs_me" => Some(ReviewState::NeedsMe),
        "at_fable" => Some(ReviewState::AtFable),
        _ => None,
    }
}

fn state_json(st: &ReviewState) -> Value {
    match st {
        ReviewState::Reviewing { rung, try_n } => json!({
            "state": "reviewing",
            "rung": rung_label(*rung),
            "try": try_n,
        }),
        ReviewState::CheckingFix { rung, try_n } => json!({
            "state": "checking_fix",
            "rung": rung_label(*rung),
            "checker_rung": rung_name(next_checker_rung(*rung)),
            "try": try_n,
        }),
        ReviewState::Passed => json!({ "state": "passed" }),
        ReviewState::NeedsMe => json!({ "state": "needs_me" }),
        ReviewState::AtFable => json!({ "state": "at_fable" }),
    }
}

fn decision_json(dec: &EscalationDecision) -> Value {
    match dec {
        EscalationDecision::ApprovePass => json!({ "decision": "approve_pass" }),
        EscalationDecision::CheckFixWithHigherRung {
            fixer_rung,
            checker_rung,
            next_round,
            next_state,
        } => json!({
            "decision": "check_fix_with_higher_rung",
            "fixer_rung": rung_name(*fixer_rung),
            "checker_rung": rung_name(*checker_rung),
            "next_round": next_round,
            "next_state": state_json(next_state),
        }),
        EscalationDecision::RetryReview {
            next_rung,
            try_n,
            next_round,
            next_state,
        } => json!({
            "decision": "retry_review",
            "next_rung": rung_name(*next_rung),
            "try": try_n,
            "next_round": next_round,
            "next_state": state_json(next_state),
        }),
        EscalationDecision::EscalateWaitingNeedsMe => {
            json!({ "decision": "escalate_waiting_needs_me" })
        }
        EscalationDecision::EscalateWaitingAtFable => {
            json!({ "decision": "escalate_waiting_at_fable" })
        }
        EscalationDecision::EscalateWaitingMaxRoundsReached => {
            json!({ "decision": "escalate_waiting_max_rounds_reached" })
        }
    }
}

/// Dispatch entry point invoked by `main`.
pub fn command(argv: &[String]) -> Option<ExitCode> {
    if argv.is_empty() || wants_help_or_version(argv) {
        return None;
    }
    let mut json_mode = argv.iter().any(|a| a == "--json");
    let start = find_command_index(argv, "review-ladder")?;

    let mut i = 0usize;
    while i < start {
        let arg = argv[i].as_str();
        if arg == "--json" {
            json_mode = true;
            i += 1;
        } else if arg == "--role" {
            let next_val = argv.get(i + 1);
            let next_ok = next_val.filter(|v| {
                !v.trim().is_empty() && !v.starts_with('-') && v.as_str() != "review-ladder"
            });
            let Some(val) = next_ok else {
                let msg = "switchboard review-ladder: missing value for --role";
                return Some(usage_err(json_mode, msg));
            };
            if let Some(code) = check_role(json_mode, val) {
                return Some(code);
            }
            i += 2;
        } else if let Some(val) = arg.strip_prefix("--role=") {
            if let Some(code) = check_role(json_mode, val) {
                return Some(code);
            }
            i += 1;
        } else {
            let msg = format!("switchboard review-ladder: unknown prefix flag `{arg}`");
            return Some(usage_err(json_mode, &msg));
        }
    }

    let Some(sub) = argv.get(start + 1).map(String::as_str) else {
        let msg = "switchboard review-ladder: expected subcommand `step`, `advise`, or `job`";
        return Some(usage_err(json_mode, msg));
    };

    let rest = &argv[start + 2..];
    match sub {
        "step" => Some(cmd_step(rest, json_mode)),
        "advise" => Some(cmd_advise(rest, json_mode)),
        "job" => Some(cmd_job(rest, json_mode)),
        other => {
            let msg = format!("switchboard review-ladder: unknown subcommand `{other}`");
            Some(usage_err(json_mode, &msg))
        }
    }
}

fn cmd_step(rest: &[String], mut json_mode: bool) -> ExitCode {
    let mut state_raw: Option<String> = None;
    let mut rung_raw: Option<String> = None;
    let mut try_raw: Option<String> = None;
    let mut outcome_raw: Option<String> = None;
    let mut loc_raw: Option<String> = None;
    let mut docs_only = false;
    let mut i = 0usize;

    while i < rest.len() {
        let arg = rest[i].as_str();
        if arg == "--json" {
            json_mode = true;
            i += 1;
        } else if arg == "--docs-only" {
            if docs_only {
                let msg = "switchboard review-ladder: duplicate --docs-only";
                return usage_err(json_mode, msg);
            }
            docs_only = true;
            i += 1;
        } else if arg == "--role" {
            let val = match take_val(rest, &mut i, "--role") {
                Ok(v) => v,
                Err(msg) => return usage_err(json_mode, &msg),
            };
            if let Some(code) = check_role(json_mode, val) {
                return code;
            }
        } else if let Some(val) = arg.strip_prefix("--role=") {
            if let Some(code) = check_role(json_mode, val) {
                return code;
            }
            i += 1;
        } else if let Some((flag, slot)) = match arg {
            "--state" => Some(("--state", &mut state_raw)),
            "--rung" => Some(("--rung", &mut rung_raw)),
            "--try" => Some(("--try", &mut try_raw)),
            "--outcome" => Some(("--outcome", &mut outcome_raw)),
            "--loc" => Some(("--loc", &mut loc_raw)),
            _ => None,
        } {
            let val = match take_val(rest, &mut i, flag) {
                Ok(v) => v,
                Err(msg) => return usage_err(json_mode, &msg),
            };
            if let Err(msg) = set_unique(slot, val.to_string(), flag) {
                return usage_err(json_mode, &msg);
            }
        } else {
            let msg = format!("switchboard review-ladder: unexpected argument `{arg}`");
            return usage_err(json_mode, &msg);
        }
    }

    let (Some(state_raw), Some(rung_raw), Some(try_raw), Some(outcome_raw)) =
        (state_raw, rung_raw, try_raw, outcome_raw)
    else {
        let msg = "switchboard review-ladder: --state, --rung, --try, and --outcome are required";
        return usage_err(json_mode, msg);
    };

    let Some(rung) = parse_rung(&rung_raw) else {
        let msg = format!("switchboard review-ladder: invalid --rung `{rung_raw}`");
        return usage_err(json_mode, &msg);
    };
    let Ok(try_n) = try_raw.parse::<u8>() else {
        let msg = format!("switchboard review-ladder: invalid --try `{try_raw}`");
        return usage_err(json_mode, &msg);
    };
    if !(1..=3).contains(&try_n) {
        let msg = "switchboard review-ladder: --try must be 1..=3";
        return usage_err(json_mode, msg);
    }
    let Some(state) = build_state(&state_raw, rung, try_n) else {
        let msg = format!("switchboard review-ladder: invalid --state `{state_raw}`");
        return usage_err(json_mode, &msg);
    };

    let outcome = match outcome_raw.trim().to_ascii_lowercase().as_str() {
        "pass" => Outcome::Pass,
        "failed" => Outcome::Failed,
        "needs_me" => Outcome::NeedsMe,
        "fixed" => {
            let Some(ref l_str) = loc_raw else {
                let msg = "switchboard review-ladder: --loc is required when --outcome fixed";
                return usage_err(json_mode, msg);
            };
            let Ok(loc) = l_str.parse::<u32>() else {
                let msg = format!("switchboard review-ladder: invalid --loc `{l_str}`");
                return usage_err(json_mode, &msg);
            };
            Outcome::Fixed {
                loc,
                docs_or_tests_only: docs_only,
            }
        }
        _ => {
            let msg = format!("switchboard review-ladder: invalid --outcome `{outcome_raw}`");
            return usage_err(json_mode, &msg);
        }
    };

    let next = step(&state, &outcome);
    let out_val = state_json(&next);
    if json_mode {
        let payload = json!({
            "small_fix_loc": SMALL_FIX_LOC,
            "max_rounds": MAX_ROUNDS,
            "next": out_val,
        });
        println!("{payload}");
    } else {
        let st_name = out_val["state"].as_str().unwrap_or("unknown");
        let rg_name = out_val["rung"].as_str().unwrap_or("-");
        println!("next_state={st_name} rung={rg_name}");
    }
    ExitCode::from(EXIT_OK)\n}

fn cmd_advise(rest: &[String], mut json_mode: bool) -> ExitCode {
    let mut repo: Option<String> = None;
    let mut pr_raw: Option<String> = None;
    let mut head_sha: Option<String> = None;
    let mut reviewed_sha: Option<String> = None;
    let mut round_raw: Option<String> = None;
    let mut state_raw: Option<String> = None;
    let mut rung_raw: Option<String> = None;
    let mut try_raw: Option<String> = None;
    let mut verdict_raw: Option<String> = None;
    let mut loc_raw: Option<String> = None;
    let mut docs_only = false;
    let mut i = 0usize;

    while i < rest.len() {
        let arg = rest[i].as_str();
        if arg == "--json" {
            json_mode = true;
            i += 1;
        } else if arg == "--docs-only" {
            if docs_only {
                let msg = "switchboard review-ladder: duplicate --docs-only";
                return usage_err(json_mode, msg);
            }
            docs_only = true;
            i += 1;
        } else if arg == "--role" {
            let val = match take_val(rest, &mut i, "--role") {
                Ok(v) => v,
                Err(msg) => return usage_err(json_mode, &msg),
            };
            if let Some(code) = check_role(json_mode, val) {
                return code;
            }
        } else if let Some(val) = arg.strip_prefix("--role=") {
            if let Some(code) = check_role(json_mode, val) {
                return code;
            }
            i += 1;
        } else if let Some((flag, slot)) = match arg {
            "--repo" => Some(("--repo", &mut repo)),
            "--pr" => Some(("--pr", &mut pr_raw)),
            "--head-sha" => Some(("--head-sha", &mut head_sha)),
            "--reviewed-sha" => Some(("--reviewed-sha", &mut reviewed_sha)),
            "--round" => Some(("--round", &mut round_raw)),
            "--state" => Some(("--state", &mut state_raw)),
            "--rung" => Some(("--rung", &mut rung_raw)),
            "--try" => Some(("--try", &mut try_raw)),
            "--verdict" => Some(("--verdict", &mut verdict_raw)),
            "--loc" => Some(("--loc", &mut loc_raw)),
            _ => None,
        } {
            let val = match take_val(rest, &mut i, flag) {
                Ok(v) => v,
                Err(msg) => return usage_err(json_mode, &msg),
            };
            if let Err(msg) = set_unique(slot, val.to_string(), flag) {
                return usage_err(json_mode, &msg);
            }
        } else {
            let msg = format!("switchboard review-ladder: unexpected argument `{arg}`");
            return usage_err(json_mode, &msg);
        }
    }

    let (
        Some(repo),
        Some(pr_raw),
        Some(head_sha),
        Some(reviewed_sha),
        Some(round_raw),
        Some(state_raw),
        Some(rung_raw),
        Some(try_raw),
        Some(verdict_raw),
    ) = (
        repo,
        pr_raw,
        head_sha,
        reviewed_sha,
        round_raw,
        state_raw,
        rung_raw,
        try_raw,
        verdict_raw,
    )
    else {
        let msg = "switchboard review-ladder: missing required flags for advise";
        return usage_err(json_mode, msg);
    };

    let Ok(pr) = pr_raw.parse::<u64>() else {
        let msg = format!("switchboard review-ladder: invalid --pr `{pr_raw}`");
        return usage_err(json_mode, &msg);
    };
    let Ok(round) = round_raw.parse::<usize>() else {
        let msg = format!("switchboard review-ladder: invalid --round `{round_raw}`");
        return usage_err(json_mode, &msg);
    };
    let Some(rung) = parse_rung(&rung_raw) else {
        let msg = format!("switchboard review-ladder: invalid --rung `{rung_raw}`");
        return usage_err(json_mode, &msg);
    };
    let Ok(try_n) = try_raw.parse::<u8>() else {
        let msg = format!("switchboard review-ladder: invalid --try `{try_raw}`");
        return usage_err(json_mode, &msg);
    };
    let Some(state) = build_state(&state_raw, rung, try_n) else {
        let msg = format!("switchboard review-ladder: invalid --state `{state_raw}`");
        return usage_err(json_mode, &msg);
    };

    let verdict = match verdict_raw.trim().to_ascii_lowercase().as_str() {
        "pass" => ReviewFixVerdict::Pass,
        "failed" => ReviewFixVerdict::Failed,
        "needs_me" => ReviewFixVerdict::NeedsMe,
        "fixed" => {
            let Some(ref l_str) = loc_raw else {
                let msg = "switchboard review-ladder: --loc is required when --verdict fixed";
                return usage_err(json_mode, msg);
            };
            let Ok(loc) = l_str.parse::<u64>() else {
                let msg = format!("switchboard review-ladder: invalid --loc `{l_str}`");
                return usage_err(json_mode, &msg);
            };
            ReviewFixVerdict::Fixed {
                loc,
                docs_or_tests_only: docs_only,
            }
        }
        _ => {
            let msg = format!("switchboard review-ladder: invalid --verdict `{verdict_raw}`");
            return usage_err(json_mode, &msg);
        }
    };

    let input = ReviewAttemptInput {
        repo,
        pr,
        expected_head_sha: head_sha.clone(),
        reviewed_sha: reviewed_sha.clone(),
        round,
        state,
        verdict,
    };

    match evaluate_review_fix_attempt(&input) {
        Ok(advice) => {
            let recorded_verdict = match advice.next_state {
                ReviewState::Passed => "PASS",
                _ => "FAIL",
            };
            let snap_verdicts = [ReviewVerdict {
                verdict: recorded_verdict.to_string(),
                sha: reviewed_sha,
                needs_me: matches!(advice.next_state, ReviewState::NeedsMe),
                comment_url: String::new(),
            }];
            let pass_next = match next_review(round, false, &snap_verdicts, &head_sha, false) {
                Next::Nothing => "nothing".to_string(),
                Next::Start { round: r } => format!("start_round_{r}"),
                Next::CapHit => "cap_hit".to_string(),
            };
            let dec = decision_json(&advice.decision);
            if json_mode {
                let payload = json!({
                    "fix_kind": advice.fix_kind,
                    "next_state": state_json(&advice.next_state),
                    "escalation": dec,
                    "review_pass_next": pass_next,
                });
                println!("{payload}");
            } else {
                let d_str = dec["decision"].as_str().unwrap_or("unknown");
                let fk = advice.fix_kind;
                println!("fix_kind={fk:?} decision={d_str} review_pass_next={pass_next}");
            }
            ExitCode::from(EXIT_OK)
        }
        Err(e) => core_err(json_mode, &e),
    }
}

fn cmd_job(rest: &[String], mut json_mode: bool) -> ExitCode {
    let mut repo: Option<String> = None;
    let mut pr_raw: Option<String> = None;
    let mut issue_raw: Option<String> = None;
    let mut size_raw: Option<String> = None;
    let mut try_raw: Option<String> = None;
    let mut builder_svc: Option<String> = None;
    let mut i = 0usize;

    while i < rest.len() {
        let arg = rest[i].as_str();
        if arg == "--json" {
            json_mode = true;
            i += 1;
        } else if arg == "--role" {
            let val = match take_val(rest, &mut i, "--role") {
                Ok(v) => v,
                Err(msg) => return usage_err(json_mode, &msg),
            };
            if let Some(code) = check_role(json_mode, val) {
                return code;
            }
        } else if let Some(val) = arg.strip_prefix("--role=") {
            if let Some(code) = check_role(json_mode, val) {
                return code;
            }
            i += 1;
        } else if let Some((flag, slot)) = match arg {
            "--repo" => Some(("--repo", &mut repo)),
            "--pr" => Some(("--pr", &mut pr_raw)),
            "--issue" => Some(("--issue", &mut issue_raw)),
            "--size" => Some(("--size", &mut size_raw)),
            "--try" => Some(("--try", &mut try_raw)),
            "--builder-service" => Some(("--builder-service", &mut builder_svc)),
            _ => None,
        } {
            let val = match take_val(rest, &mut i, flag) {
                Ok(v) => v,
                Err(msg) => return usage_err(json_mode, &msg),
            };
            if let Err(msg) = set_unique(slot, val.to_string(), flag) {
                return usage_err(json_mode, &msg);
            }
        } else {
            let msg = format!("switchboard review-ladder: unexpected argument `{arg}`");
            return usage_err(json_mode, &msg);
        }
    }

    let (Some(repo), Some(pr_raw), Some(issue_raw), Some(size_raw), Some(builder_svc)) =
        (repo, pr_raw, issue_raw, size_raw, builder_svc)
    else {
        let msg =
            "switchboard review-ladder: --repo, --pr, --issue, --size, and --builder-service are required";
        return usage_err(json_mode, msg);
    };

    let Ok(pr) = pr_raw.parse::<u64>() else {
        let msg = format!("switchboard review-ladder: invalid --pr `{pr_raw}`");
        return usage_err(json_mode, &msg);
    };
    let Ok(issue) = issue_raw.parse::<u64>() else {
        let msg = format!("switchboard review-ladder: invalid --issue `{issue_raw}`");
        return usage_err(json_mode, &msg);
    };
    if pr == 0 || issue == 0 {
        let err = CoreError::Refused("pr and issue numbers must be >= 1".to_string());
        return core_err(json_mode, &err);
    }

    let try_n = match try_raw {
        Some(ref raw) => match raw.parse::<u8>() {
            Ok(n) if (1..=3).contains(&n) => n,
            _ => {
                let msg = format!("switchboard review-ladder: invalid --try `{raw}`");
                return usage_err(json_mode, &msg);
            }
        },
        None => 1,
    };

    let rung = first_rung(&size_raw);
    let payload = review_job(&repo, pr, issue, rung, try_n, &builder_svc);
    if json_mode {
        println!("{payload}");
    } else {
        let rl = rung_label(rung);
        println!("review_job repo={repo} pr={pr} issue={issue} rung={rl} try={try_n}");
    }
    ExitCode::from(EXIT_OK)
}
