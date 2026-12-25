//! The bug ledger (`bugs.jsonl`) reads and writes its lines through `line_file`.

use std::path::PathBuf;
use switchboard_core::bug::intake::{self, Report};
use switchboard_core::CoreError;

fn tmp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("sb-bug-lines-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn report(id: &str) -> Report {
    Report {
        id: id.into(),
        source: "drop".into(),
        app: "notes".into(),
        version: None,
        report_class: "bug".into(),
        symptom: "Saving loses the last line".into(),
        steps: vec!["Save".into()],
        error_signature: None,
        severity: "data-loss".into(),
        raw_copy: "raw/x".into(),
    }
}

fn row(id: &str) -> String {
    format!(
        r#"{{"id":"{id}","repo":"o/notes","issue":1,"reports":["{id}-r"],"error_signature":null,"severity":"crash","status":"open","attempts":0}}"#
    )
}

#[test]
fn a_blank_line_between_two_rows_reads_as_two_bugs() {
    let ledger = tmp("blank").join("bugs.jsonl");
    std::fs::write(&ledger, format!("{}\n  \n{}\n", row("a"), row("b"))).unwrap();
    let bugs = intake::read_bugs(&ledger).unwrap();
    let ids: Vec<&str> = bugs.iter().map(|b| b.id.as_str()).collect();
    assert_eq!(ids, ["a", "b"]);
}

#[test]
fn a_bad_line_is_a_parse_error_that_names_the_ledger() {
    let ledger = tmp("bad").join("bugs.jsonl");
    std::fs::write(&ledger, format!("{}\n{{\n", row("a"))).unwrap();
    let err = intake::read_bugs(&ledger).unwrap_err();
    assert!(
        matches!(&err, CoreError::Parse(m) if m.starts_with("bugs.jsonl: ")),
        "{err}"
    );
}

#[test]
fn record_then_link_leaves_one_whole_line_per_bug_and_nothing_else() {
    let dir = tmp("write");
    let ledger = dir.join("bugs.jsonl");
    assert!(intake::read_bugs(&ledger).unwrap().is_empty());
    std::fs::write(&ledger, format!("{}\n\n", row("a"))).unwrap();
    let filed = intake::record(&ledger, &report("r1"), "o/notes", 7).unwrap();
    intake::link_duplicate(&ledger, &filed.id, "r2").unwrap();
    let text = std::fs::read_to_string(&ledger).unwrap();
    assert!(text.ends_with('\n'), "{text:?}");
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 2, "{text:?}");
    assert!(lines.iter().all(|l| l.starts_with('{') && l.ends_with('}')));
    assert_eq!(
        intake::read_bugs(&ledger).unwrap()[1].reports,
        vec!["r1", "r2"]
    );
    let names: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    assert_eq!(names, ["bugs.jsonl"]);
}
