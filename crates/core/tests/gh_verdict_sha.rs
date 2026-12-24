//! Locked tests for #561 (AUTO-3: a verdict line may end with the head sha the review was of).

use serde_json::json;
use switchboard_core::github::merge::eligibility;
use switchboard_core::github::poll::{parse_repo, verdict_in};

const SHA40: &str = "cccccccccccccccccccccccccccccccccccccccc";

#[test]
fn a_trailing_head_sha_is_allowed_after_pass_or_fail() {
    assert_eq!(verdict_in("VERDICT: PASS 0123abc"), Some("PASS"));
    assert_eq!(
        verdict_in("`VERDICT: FAIL aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa`"),
        Some("FAIL")
    );
    assert_eq!(verdict_in("**VERDICT: PASS** 0123abc"), Some("PASS"));
    assert_eq!(verdict_in(&format!("VERDICT: PASS {SHA40}")), Some("PASS"));
}

#[test]
fn anything_else_after_the_verdict_is_not_a_verdict() {
    assert_eq!(verdict_in("VERDICT: PASS pending"), None);
    assert_eq!(verdict_in("VERDICT: PASS 0123abc extra"), None);
    assert_eq!(verdict_in("VERDICT: MAYBE 0123abc"), None);
    assert_eq!(verdict_in("The VERDICT: PASS 0123abc"), None);
}

#[test]
fn a_sha_must_be_seven_to_forty_hex_characters() {
    assert_eq!(verdict_in("VERDICT: PASS 0123ab"), None, "six characters");
    assert_eq!(
        verdict_in(&format!("VERDICT: PASS {SHA40}c")),
        None,
        "41 characters"
    );
    assert_eq!(verdict_in("VERDICT: PASS 0123abz"), None, "not hexadecimal");
}

#[test]
fn a_verdict_with_a_head_sha_is_recorded_by_parse_repo() {
    let data = json!({
      "repository": {
        "isArchived": false,
        "labels": { "nodes": [] },
        "milestones": { "nodes": [] },
        "issues": { "nodes": [] },
        "pullRequests": { "nodes": [
          { "number": 80, "title": "Sha", "state": "OPEN",
            "headRefName": "qwen/561-sha", "headRefOid": SHA40,
            "labels": { "nodes": [] },
            "closingIssuesReferences": { "nodes": [] },
            "comments": { "nodes": [
              { "body": format!("Reviewed.\n\nVERDICT: PASS {SHA40}"),
                "createdAt": "2026-11-08T12:00:00Z" }
            ] },
            "commits": { "nodes": [
              { "commit": { "oid": SHA40, "committedDate": "2026-11-08T10:00:00Z",
                            "statusCheckRollup": null } }
            ] } }
        ] },
        "roadmap": null,
        "codeMap": null
      }
    });
    let s = parse_repo("o/r", &data, 0).unwrap();
    let v = &s.pulls[0].verdicts;
    assert_eq!(v.len(), 1, "the one comment with a verdict line is read");
    assert_eq!(v[0].verdict, "PASS");
    assert_eq!(v[0].sha, SHA40);
}

const OLD40: &str = "0123abcddddddddddddddddddddddddddddddddd";

/// The sha recorded for a comment posted after both commits, `OLD40` then the head `SHA40`.
fn recorded(line: &str) -> (String, String) {
    let data = json!({
      "repository": {
        "pullRequests": { "nodes": [
          { "number": 81, "title": "Two", "state": "OPEN", "headRefOid": SHA40,
            "comments": { "nodes": [
              { "body": line, "createdAt": "2026-11-08T12:00:00Z" }
            ] },
            "commits": { "nodes": [
              { "commit": { "oid": OLD40, "committedDate": "2026-11-08T10:00:00Z" } },
              { "commit": { "oid": SHA40, "committedDate": "2026-11-08T11:00:00Z",
                            "statusCheckRollup": { "state": "SUCCESS" } } }
            ] } }
        ] }
      }
    });
    let s = parse_repo("o/r", &data, 0).unwrap();
    let pr = &s.pulls[0];
    assert_eq!(pr.verdicts.len(), 1, "{line}");
    (
        pr.verdicts[0].sha.clone(),
        format!("{:?}", eligibility(pr, false)),
    )
}

#[test]
fn a_pass_that_names_an_older_commit_is_not_on_the_head() {
    for line in [
        format!("VERDICT: PASS {OLD40}"),
        "VERDICT: PASS 0123abc".to_string(),
        "VERDICT: PASS 0123ABC".to_string(),
    ] {
        assert_eq!(
            recorded(&line),
            (OLD40.to_string(), "PassNotOnHead".to_string()),
            "{line}"
        );
    }
}

#[test]
fn a_pass_that_names_no_commit_of_the_pr_is_not_on_the_head() {
    assert_eq!(
        recorded("VERDICT: PASS fffffff"),
        ("fffffff".to_string(), "PassNotOnHead".to_string())
    );
}

#[test]
fn a_pass_that_names_the_head_or_nothing_is_on_the_head() {
    for line in [
        "VERDICT: PASS ccccccc",
        "VERDICT: PASS CCCCCCCC",
        "VERDICT: PASS",
    ] {
        assert_eq!(
            recorded(line),
            (SHA40.to_string(), "Eligible".to_string()),
            "{line}"
        );
    }
}

#[test]
fn a_line_is_a_verdict_only_with_one_sha_at_its_end() {
    for (body, want) in [
        ("VERDICT: PASS 0123ABC", Some("PASS")),
        ("VERDICT:\tPASS\t0123abc\r\n", Some("PASS")),
        ("VERDICT: PASS `0123abc`", Some("PASS")),
        ("```\nVERDICT: PASS 0123abc\n```", Some("PASS")),
        ("VERDICT: PASS 0123abc\nVERDICT: FAIL 0123abc", Some("FAIL")),
        ("VERDICT: FAIL 0123abc\nVERDICT: PASS 0123abc", Some("PASS")),
        ("VERDICT: PASS 0123abc 0123abc", None),
        ("0123abc VERDICT: PASS", None),
        ("VERDICT: 0123abc PASS", None),
        ("VERDICT: PASS0123abc", None),
        ("VERDICT: PASS 0123abc.", None),
        ("VERDICT: PASS (0123abc)", None),
        ("> VERDICT: PASS 0123abc", None),
        ("VERDICT: 0123abc", None),
        ("VERDICT: PASS\n0123abc extra", Some("PASS")),
        ("0123abc", None),
    ] {
        assert_eq!(verdict_in(body), want, "{body:?}");
    }
}
