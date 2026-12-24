// Tests for what the `sky` command answers through `sky_reply`: the refusal with no snapshot
// keeps the read's warnings (GH-1, SHELL-3). `commands.rs` takes this file in with
// `#[cfg(test)] #[path = "sky_refusal_tests.rs"] mod sky_refusal_tests;`.
use super::*;
use serde_json::{json, Value};

fn warning() -> Warning {
    Warning {
        file: "/d/snapshot/o__a.json".to_string(),
        reason: "bad".to_string(),
    }
}

fn answer(model: Option<SkyModel>, warnings: Vec<Warning>) -> SkyAnswer {
    SkyAnswer {
        model,
        rows: Vec::new(),
        warnings,
    }
}

fn no_snapshot() -> FaceError {
    FaceError::new("sky", &CoreError::GitHub("no snapshot yet".into()))
}

fn keys(value: &Value) -> Vec<&str> {
    value
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect()
}

#[test]
fn no_model_is_the_no_snapshot_error_with_the_warnings() {
    let err = sky_reply(answer(None, vec![warning()]))
        .err()
        .expect("no model is an error");
    assert_eq!(err.command, "sky");
    assert_eq!(err.lines, no_snapshot().lines);
    assert_eq!(err.warnings, vec![warning()]);
}

#[test]
fn an_error_sends_the_warnings_key_only_when_it_has_one() {
    let mut err = no_snapshot();
    let bare = serde_json::to_value(&err).unwrap();
    assert_eq!(keys(&bare), ["command", "lines"]);
    err.warnings.push(warning());
    let with = serde_json::to_value(&err).unwrap();
    assert_eq!(keys(&with), ["command", "lines", "warnings"]);
    assert_eq!(
        with["warnings"],
        json!([{ "file": "/d/snapshot/o__a.json", "reason": "bad" }])
    );
}

#[test]
fn a_model_is_answered_with_its_fields_and_the_warnings() {
    let model = SkyModel {
        age_minutes: 5,
        priority_age_days: None,
        constellations: Vec::new(),
    };
    let reply = sky_reply(answer(Some(model), vec![warning()])).expect("a model is an answer");
    let reply = serde_json::to_value(&reply).unwrap();
    assert_eq!(
        keys(&reply),
        [
            "ageMinutes",
            "priorityAgeDays",
            "constellations",
            "warnings"
        ]
    );
    assert_eq!(reply["ageMinutes"], json!(5));
    assert_eq!(reply["warnings"][0]["file"], json!("/d/snapshot/o__a.json"));
}
