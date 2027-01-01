use std::process::Command;

use serde_json::Value;

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_switchboard"))
}

#[test]
fn review_ladder_step_advise_and_job_cli_faces() {
    let small_fix = bin()
        .args([
            "review-ladder",
            "step",
            "--state",
            "reviewing",
            "--rung",
            "easy",
            "--try",
            "1",
            "--outcome",
            "fixed",
            "--loc",
            "18",
            "--json",
        ])
        .output()
        .expect("run review-ladder step");
    assert_eq!(small_fix.status.code(), Some(0));
    let sv: Value = serde_json::from_slice(&small_fix.stdout).unwrap();
    assert_eq!(sv["small_fix_loc"], 30);
    assert_eq!(sv["next"]["state"], "passed");

    let large_fix = bin()
        .args([
            "review-ladder",
            "advise",
            "--repo",
            "org/alpha",
            "--pr",
            "14",
            "--head-sha",
            "abc1234",
            "--reviewed-sha",
            "abc1234",
            "--round",
            "1",
            "--state",
            "reviewing",
            "--rung",
            "medium",
            "--try",
            "1",
            "--verdict",
            "fixed",
            "--loc",
            "48",
            "--json",
        ])
        .output()
        .expect("run review-ladder advise");
    assert_eq!(large_fix.status.code(), Some(0));
    let av: Value = serde_json::from_slice(&large_fix.stdout).unwrap();
    assert_eq!(av["fix_kind"], "large_code_fix");
    assert_eq!(av["escalation"]["decision"], "check_fix_with_higher_rung");
    assert_eq!(av["escalation"]["checker_rung"], "hard");
    assert_eq!(av["review_pass_next"], "start_round_2");

    let job_out = bin()
        .args([
            "review-ladder",
            "job",
            "--repo",
            "org/alpha",
            "--pr",
            "14",
            "--issue",
            "9",
            "--size",
            "hard",
            "--try",
            "2",
            "--builder-service",
            "gemini",
            "--json",
        ])
        .output()
        .expect("run review-ladder job");
    assert_eq!(job_out.status.code(), Some(0));
    let jv: Value = serde_json::from_slice(&job_out.stdout).unwrap();
    assert_eq!(jv["kind"], "review");
    assert_eq!(jv["rung"], "hard");
    assert_eq!(jv["try"], 2);
    assert_eq!(jv["not_service"], "gemini");

    // Carbon: mismatched SHAs fail closed with exit 1.
    let bad_sha = bin()
        .args([
            "review-ladder",
            "advise",
            "--repo",
            "org/alpha",
            "--pr",
            "14",
            "--head-sha",
            "abc1234",
            "--reviewed-sha",
            "stale999",
            "--round",
            "1",
            "--state",
            "reviewing",
            "--rung",
            "easy",
            "--try",
            "1",
            "--verdict",
            "pass",
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(bad_sha.status.code(), Some(1));
}
