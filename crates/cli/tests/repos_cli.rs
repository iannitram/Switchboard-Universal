use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use switchboard_core::github::snapshot::SnapshotStore;
use switchboard_core::github::RepoSnapshot;

fn folder(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sb-repos-cli-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}
fn run_in(argv: &[&str], data: &Path, cwd: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_switchboard"))
        .args(argv)
        .current_dir(cwd)
        .env("SWITCHBOARD_DATA", data)
        .env("SWITCHBOARD_CONFIG", data.join("config"))
        .env("SWITCHBOARD_STATE", data.join("no-state"))
        .env("SWITCHBOARD_PIPELINE", data.join("no-pipeline"))
        .env("FLEET_MACHINE", "test-box")
        .env_remove("FLEET_ROOT")
        .env_remove("FLEET_STATE_DIR")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .expect("run switchboard")
}
fn run(argv: &[&str], data: &Path) -> Output {
    run_in(argv, data, data)
}
fn out_s(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}
fn err_s(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

#[test]
fn empty_list_text_and_json() {
    let d = folder("empty");
    let o = run(&["repos"], &d);
    assert_eq!(
        (o.status.code(), out_s(&o).as_str()),
        (Some(0), "No repos are picked.\n")
    );
    let o = run(&["repos", "--json"], &d);
    assert_eq!(o.status.code(), Some(0));
    assert_eq!(
        serde_json::from_str::<Value>(&out_s(&o)).unwrap(),
        json!({"order": [], "updated_at": null})
    );
}

#[test]
fn set_and_list_then_unpick_prints_taken_off_line() {
    let d = folder("set-unpick");
    assert_eq!(
        out_s(&run(&["repos", "set", "a/one", "b/two"], &d)),
        "Watching 2 repo(s).\n"
    );
    assert_eq!(out_s(&run(&["repos"], &d)), "a/one\nb/two\n");
    let o = run(&["repos", "set", "a/one"], &d);
    assert_eq!(o.status.code(), Some(0));
    assert_eq!(out_s(&o), "Watching 1 repo(s).\nTaken off the list: b/two. A repo off the list is no longer read, shown or backed up weekly; its stored data and its backups stay on disk.\n");
    assert_eq!(
        out_s(&run(&["repos", "set", "a/one"], &d)),
        "Watching 1 repo(s).\n"
    );
}

#[test]
fn set_takes_off_repo_known_only_from_stored_snapshot() {
    let d = folder("snap-only");
    SnapshotStore::new(&d)
        .save(&RepoSnapshot {
            repo: "c/three".into(),
            read_at: 1_700_000_000,
            ..Default::default()
        })
        .unwrap();
    let o = run(&["repos", "set", "a/one"], &d);
    assert_eq!(o.status.code(), Some(0));
    assert!(out_s(&o).contains("Taken off the list: c/three."));
}

#[test]
fn set_json_includes_taken_off_and_sends_line_to_stderr() {
    let d = folder("set-json");
    assert_eq!(
        run(&["repos", "set", "a/one", "b/two"], &d).status.code(),
        Some(0)
    );
    let o = run(&["repos", "set", "a/one", "--json"], &d);
    assert_eq!(o.status.code(), Some(0));
    let v: Value = serde_json::from_str(&out_s(&o)).unwrap();
    assert_eq!(
        (&v["order"], &v["taken_off"], v["updated_at"].is_i64()),
        (&json!(["a/one"]), &json!(["b/two"]), true)
    );
    assert!(err_s(&o).contains("Taken off the list: b/two."));
    let o = run(&["repos", "set", "a/one", "--json"], &d);
    let v: Value = serde_json::from_str(&out_s(&o)).unwrap();
    assert_eq!(v["taken_off"], json!([]));
    assert!(!err_s(&o).contains("Taken off the list:"));
    let v: Value = serde_json::from_str(&out_s(&run(&["repos", "--json"], &d))).unwrap();
    assert!(v.get("taken_off").is_none());
}

#[test]
fn duplicate_repo_is_refused_without_changing_file() {
    let d = folder("dup");
    assert_eq!(run(&["repos", "set", "a/one"], &d).status.code(), Some(0));
    let before = std::fs::read_to_string(d.join("priority.json")).unwrap();
    let o = run(&["repos", "set", "a/one", "a/one"], &d);
    assert_eq!(o.status.code(), Some(1));
    assert!(err_s(&o).contains("switchboard repos: ") && err_s(&o).contains("listed twice"));
    assert_eq!(
        std::fs::read_to_string(d.join("priority.json")).unwrap(),
        before
    );
}

#[test]
fn missing_repo_or_unknown_word_is_usage_error() {
    let d = folder("usage");
    assert_eq!(run(&["repos", "set"], &d).status.code(), Some(2));
    assert_eq!(run(&["repos", "list"], &d).status.code(), Some(2));
}

#[test]
fn job_worktree_refuses_set_but_allows_list() {
    let d = folder("worktree");
    let wt = d.join("job-wt");
    std::fs::create_dir_all(&wt).unwrap();
    std::fs::write(
        wt.join(".git"),
        "gitdir: /tmp/somewhere/worktrees/fleet-job\n",
    )
    .unwrap();
    let o = run_in(&["repos", "set", "a/one"], &d, &wt);
    assert_eq!(o.status.code(), Some(1));
    assert!(err_s(&o).contains("refused in a job worktree"));
    assert!(!d.join("priority.json").exists());
    let o = run_in(&["repos"], &d, &wt);
    assert_eq!(
        (o.status.code(), out_s(&o).as_str()),
        (Some(0), "No repos are picked.\n")
    );
}
