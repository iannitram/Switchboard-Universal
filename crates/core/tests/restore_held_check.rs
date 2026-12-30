//! BAK-3: a held restore pass re-checks the backup folder with `read_backup` and refuses if the
//! backup manifest's `taken_at` changed since the whole pass read it.

use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::Command;
use switchboard_core::backup::{
    restore_held_over_live_from, restore_over_live_from, restore_to_new_marked_from, write_json,
    FileSource, Made, Pass, RecordedAnswers, Remote,
};
use switchboard_core::fleet::FleetBridge;
use switchboard_core::github::transport::{Recorded, RestAnswer};
use switchboard_core::rules::{Caller, Face};
use switchboard_core::CoreError;

const LIVE: &str = "owner/demo";
const NEW: &str = "owner/restored";
const TAKEN_FIRST: &str = "2026-11-09T14:00:00Z";
const TAKEN_SECOND: &str = "2026-11-16T14:00:00Z";

struct NoFiles;
impl FileSource for NoFiles {
    fn fetch(&self, url: &str) -> Result<Vec<u8>, CoreError> {
        Err(CoreError::GitHub(format!("GET {url}: not expected")))
    }
}

const STUB: &str = r#"import hashlib, json, os, sys
here = os.path.dirname(os.path.abspath(__file__))
args = sys.argv[1:]
with open(os.path.join(here, "calls.log"), "a") as f:
    f.write(json.dumps(args) + "\n")
items_file = os.path.join(here, "items.json")
items = json.load(open(items_file)) if os.path.exists(items_file) else []
sub = args[1] if len(args) > 1 else ""
def key_of(item):
    what = item.get("title") or item.get("name") or json.dumps([item.get("number"), item.get("body")])
    return hashlib.sha1(("%s|%s|%s" % (item["kind"], item["repo"].lower(), what)).encode()).hexdigest()[:16]
added = []
if sub == "add-batch":
    seen = set(key_of(i) for i in items)
    for item in json.load(open(args[2])):
        added.append({"key": key_of(item), "added": key_of(item) not in seen, "status": "pending"})
        seen.add(key_of(item))
        items.append(item)
    json.dump(items, open(items_file, "w"))
counts = {"pending": 0, "done": 0, "exists": 0, "failed": 0}
record = {}
for item in items:
    counts["done"] += 1
    record.setdefault(key_of(item), {"key": key_of(item), "status": "done", "result": "created"})
json.dump({"version": 1, "items": list(record.values())}, open(os.path.join(here, "queue.json"), "w"))
if sub == "add-batch":
    print(json.dumps(added))
    sys.exit(0)
print(json.dumps({"counts": counts, "total": len(items), "dir": here}))
"#;

fn scratch(tag: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "sb-held-check-{tag}-{}-{nanos}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args([
            "-c",
            "user.name=Switchboard Test",
            "-c",
            "user.email=test@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "-c",
            "init.defaultBranch=master",
        ])
        .args(args)
        .output()
        .expect("git runs");
    assert!(
        out.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

struct Fixture {
    backup: PathBuf,
    source: PathBuf,
    server: PathBuf,
    stub: PathBuf,
    fleet: FleetBridge,
}

fn write_backup(source: &Path, backup: &Path, taken_at: &str) {
    let _ = std::fs::remove_dir_all(backup);
    let answers = RecordedAnswers {
        repo: LIVE.to_string(),
        issues: vec![json!({
            "number": 1,
            "title": "Bug",
            "body": "broken",
            "state": "open",
            "labels": [],
            "milestone": null
        })],
        ..RecordedAnswers::default()
    };
    let mut manifest = write_json(&answers, backup, taken_at).unwrap();
    manifest.refs = 1;
    std::fs::write(
        backup.join("manifest.json"),
        serde_json::to_string_pretty(&manifest).unwrap(),
    )
    .unwrap();
    git(
        source,
        &[
            "bundle",
            "create",
            "-q",
            &backup.join("repo.bundle").to_string_lossy(),
            "--all",
        ],
    );
}

fn fixture(tag: &str) -> Fixture {
    let root = scratch(tag);
    let source = root.join("source");
    std::fs::create_dir_all(&source).unwrap();
    git(&source, &["init", "-q", "-b", "master"]);
    std::fs::write(source.join("a.txt"), "a\n").unwrap();
    git(&source, &["add", "a.txt"]);
    git(&source, &["commit", "-q", "-m", "first"]);
    let backup = root.join("backup");
    write_backup(&source, &backup, TAKEN_FIRST);
    let server = root.join("server");
    let target = server.join(format!("{NEW}.git"));
    std::fs::create_dir_all(&target).unwrap();
    git(&target, &["init", "-q", "--bare"]);
    let pipeline = root.join("pipeline");
    let stub = pipeline.join("tools").join("fleet");
    std::fs::create_dir_all(&stub).unwrap();
    std::fs::write(stub.join("fleet.py"), STUB).unwrap();
    let fleet = FleetBridge::with_root(&pipeline);
    Fixture {
        backup,
        source,
        server,
        stub,
        fleet,
    }
}

fn answer(status: u16, body: Value) -> RestAnswer {
    RestAnswer {
        status,
        etag: None,
        body,
    }
}

fn rest(answers: Vec<RestAnswer>) -> Recorded {
    Recorded::new(Vec::new(), answers)
}

fn remote<'a>(f: &Fixture, api: &'a Recorded) -> Remote<'a> {
    Remote {
        git_base: f.server.to_string_lossy().into_owned(),
        git_config: Vec::new(),
        api,
        files: &NoFiles,
    }
}

fn app_caller() -> Caller {
    Caller {
        face: Face::Gui,
        role: None,
        in_job_worktree: false,
        confirmed_in_app: true,
    }
}

fn queue_calls(f: &Fixture) -> Vec<String> {
    std::fs::read_to_string(f.stub.join("calls.log"))
        .map(|t| t.lines().map(String::from).collect())
        .unwrap_or_default()
}

fn clear_queue_calls(f: &Fixture) {
    let _ = std::fs::remove_file(f.stub.join("calls.log"));
}

#[test]
fn empty_taken_at_is_omitted_and_missing_key_loads() {
    let made = Made::default();
    let value = serde_json::to_value(&made).unwrap();
    assert!(value.get("taken_at").is_none(), "{value}");
    let loaded: Made = serde_json::from_str(r#"{"issues":{},"milestones":{}}"#).unwrap();
    assert_eq!(loaded.taken_at, "");
}

#[test]
fn whole_pass_over_live_sets_taken_at_and_unchanged_held_pass_succeeds() {
    let f = fixture("live-ok");
    let api = rest(vec![
        answer(200, json!({"name": "restored"})),
        answer(200, json!([])),
        answer(200, json!([])),
        answer(200, json!([])),
        answer(200, json!([])),
        answer(200, json!({"name": "restored"})),
        answer(200, json!([])),
        answer(200, json!([])),
    ]);
    let report = restore_over_live_from(
        &app_caller(),
        &f.fleet,
        &f.backup,
        NEW,
        true,
        &remote(&f, &api),
    )
    .unwrap();
    assert_eq!(report.made.taken_at, TAKEN_FIRST);
    let held = restore_held_over_live_from(
        &app_caller(),
        &f.fleet,
        &f.backup,
        NEW,
        true,
        &report.made,
        &remote(&f, &api),
    )
    .unwrap();
    assert_eq!(held.made.taken_at, TAKEN_FIRST);
}

#[test]
fn held_pass_refuses_when_taken_at_changed_and_queues_nothing() {
    let f = fixture("changed");
    write_backup(&f.source, &f.backup, TAKEN_SECOND);
    let made = Made {
        taken_at: TAKEN_FIRST.to_string(),
        ..Made::default()
    };
    let expected = format!(
        "restore {LIVE}: the backup changed since the first confirm (taken {TAKEN_FIRST}, now {TAKEN_SECOND}); drop this request and ask for the restore again"
    );

    let live_api = rest(vec![answer(200, json!({"name": "restored"}))]);
    clear_queue_calls(&f);
    let err = restore_held_over_live_from(
        &app_caller(),
        &f.fleet,
        &f.backup,
        NEW,
        true,
        &made,
        &remote(&f, &live_api),
    )
    .unwrap_err();
    assert_eq!(err, CoreError::Refused(expected.clone()));
    assert!(queue_calls(&f).is_empty());

    let new_api = rest(vec![]);
    clear_queue_calls(&f);
    let err = restore_to_new_marked_from(
        &app_caller(),
        &f.fleet,
        &f.backup,
        (LIVE, NEW),
        true,
        &Pass::Held(made),
        &remote(&f, &new_api),
        None,
    )
    .unwrap_err();
    assert_eq!(err, CoreError::Refused(expected));
    assert!(queue_calls(&f).is_empty());
}

#[test]
fn held_pass_returns_read_backup_error_on_damaged_backup_and_queues_nothing() {
    let f = fixture("damaged");
    std::fs::write(f.backup.join("issues.json"), "[]\n").unwrap();
    let made = Made {
        taken_at: TAKEN_FIRST.to_string(),
        ..Made::default()
    };

    let live_api = rest(vec![answer(200, json!({"name": "restored"}))]);
    clear_queue_calls(&f);
    let err = restore_held_over_live_from(
        &app_caller(),
        &f.fleet,
        &f.backup,
        NEW,
        true,
        &made,
        &remote(&f, &live_api),
    )
    .unwrap_err();
    assert!(!matches!(err, CoreError::Refused(_)), "{err:?}");
    assert!(queue_calls(&f).is_empty());

    let new_api = rest(vec![]);
    clear_queue_calls(&f);
    let err = restore_to_new_marked_from(
        &app_caller(),
        &f.fleet,
        &f.backup,
        (LIVE, NEW),
        true,
        &Pass::Held(made),
        &remote(&f, &new_api),
        None,
    )
    .unwrap_err();
    assert!(!matches!(err, CoreError::Refused(_)), "{err:?}");
    assert!(queue_calls(&f).is_empty());
}

#[test]
fn held_pass_with_empty_taken_at_checks_and_proceeds() {
    let f = fixture("empty-taken");
    let made = Made::default();
    let live_api = rest(vec![
        answer(200, json!({"name": "restored"})),
        answer(200, json!([])),
        answer(200, json!([])),
    ]);
    restore_held_over_live_from(
        &app_caller(),
        &f.fleet,
        &f.backup,
        NEW,
        true,
        &made,
        &remote(&f, &live_api),
    )
    .unwrap();

    let new_api = rest(vec![answer(200, json!([])), answer(200, json!([]))]);
    let report = restore_to_new_marked_from(
        &app_caller(),
        &f.fleet,
        &f.backup,
        (LIVE, NEW),
        true,
        &Pass::Held(made),
        &remote(&f, &new_api),
        None,
    )
    .unwrap();
    assert_eq!(report.made.into.as_deref(), Some(NEW));
}
