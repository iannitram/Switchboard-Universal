use std::cell::RefCell;
use std::collections::BTreeMap;

use switchboard_core::workloop::judge::{
    check_file_fence, judge_round, tail_utf8, CheckExecution, CheckRunner, CheckValue,
};
use switchboard_core::workloop::{LockedCheck, StarSpec};
use switchboard_core::CoreError;

struct MapRunner {
    results: BTreeMap<String, CheckExecution>,
    calls: RefCell<Vec<String>>,
}

impl CheckRunner for MapRunner {
    fn run_check(
        &self,
        _star: &StarSpec,
        check: &LockedCheck,
    ) -> Result<CheckExecution, CoreError> {
        self.calls.borrow_mut().push(check.name.clone());
        Ok(self.results[&check.name].clone())
    }
}

fn sample_star() -> StarSpec {
    StarSpec {
        repo: "org/app".to_string(),
        issue: 7,
        node_id: None,
        title: "Judge test".to_string(),
        size: "S".to_string(),
        brief: "Build module".to_string(),
        files_allowed: vec![
            "crates/core/src/workloop/*.rs".to_string(),
            "docs/**".to_string(),
        ],
        locked_test_files: vec!["crates/core/src/workloop/locked_test.rs".to_string()],
        code_map_modules: Vec::new(),
        checks: vec![
            LockedCheck {
                name: "build".to_string(),
                command: "cargo check".to_string(),
                required_for_good: true,
            },
            LockedCheck {
                name: "tests".to_string(),
                command: "cargo test".to_string(),
                required_for_good: true,
            },
            LockedCheck {
                name: "visual".to_string(),
                command: "compare".to_string(),
                required_for_good: true,
            },
        ],
    }
}

#[test]
fn judge_runs_every_check_even_when_first_fails_and_blocks_all_good() {
    let mut results = BTreeMap::new();
    results.insert(
        "build".to_string(),
        CheckExecution {
            status: CheckValue::NotGood,
            exit_code: 1,
            reason: "compile error".to_string(),
            output: "err".to_string(),
        },
    );
    results.insert(
        "tests".to_string(),
        CheckExecution {
            status: CheckValue::Passed,
            exit_code: 0,
            reason: "ran ok".to_string(),
            output: String::new(),
        },
    );
    results.insert(
        "visual".to_string(),
        CheckExecution {
            status: CheckValue::Unverified,
            exit_code: 0,
            reason: "no reference".to_string(),
            output: String::new(),
        },
    );
    let runner = MapRunner {
        results,
        calls: RefCell::new(Vec::new()),
    };

    let judgment = judge_round(&sample_star(), &[], &runner, 64).unwrap();
    assert_eq!(*runner.calls.borrow(), vec!["build", "tests", "visual"]);
    assert!(!judgment.all_good());
    assert_eq!(judgment.not_good().len(), 3);
    assert_eq!(judgment.unverified_names(), vec!["visual"]);
}

#[test]
fn file_fence_flags_outside_globs_and_locked_tests_inside_allowed_dirs() {
    let changed = vec![
        "./crates/core/src/workloop/judge.rs".to_string(),
        "docs\\nested\\guide.md".to_string(),
        "crates/core/src/workloop/locked_test.rs".to_string(),
        "crates/cli/src/main.rs".to_string(),
    ];
    let allowed = vec![
        "crates/core/src/workloop/*.rs".to_string(),
        "docs/**".to_string(),
    ];
    let locked = vec!["crates/core/src/workloop/locked_test.rs".to_string()];

    let violations = check_file_fence(&changed, &allowed, &locked);
    assert_eq!(violations.len(), 2);
    assert_eq!(
        violations[0].path,
        "crates/core/src/workloop/locked_test.rs"
    );
    assert_eq!(violations[0].reason, "locked test file modified");
    assert_eq!(violations[1].path, "crates/cli/src/main.rs");
    assert_eq!(violations[1].reason, "outside files_allowed");
}

#[test]
fn tail_utf8_never_splits_multibyte_chars() {
    let text = "abc-éé🦀";
    let tail = tail_utf8(text, 5);
    assert!(std::str::from_utf8(tail.as_bytes()).is_ok());
    assert_eq!(tail, "🦀");
}

#[test]
fn nested_double_star_with_extension_matches_deep_paths() {
    let violations = switchboard_core::workloop::judge::check_file_fence(
        &[
            "crates/core/src/workloop/a/b/c.rs".to_string(),
            "crates/core/src/lib.rs".to_string(),
            "crates/core/src/notes.md".to_string(),
        ],
        &["crates/**/*.rs".to_string()],
        &[],
    );
    assert_eq!(violations.len(), 1);
    assert_eq!(violations[0].path, "crates/core/src/notes.md");
}
