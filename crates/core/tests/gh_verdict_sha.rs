//! Locked tests for #561 (AUTO-3: a verdict line may end with the head sha the review was of).

use serde_json::json;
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
