//! FD-2, FD-11: paid labeller calls for asks with no chat thread are recorded in
//! `<data>/labelling-costs.jsonl`, never in the fleet ledger and without opening a thread.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde_json::{json, Value};
use switchboard_core::fleet::FleetBridge;
use switchboard_core::frontdoor::adapters::ChatTransport;
use switchboard_core::frontdoor::ask::{ask_on, tally_label, Asked, Seams};
use switchboard_core::frontdoor::label_costs::{path, read, record, LABEL_COSTS_FILE};
use switchboard_core::frontdoor::labeller::{LabelSpent, SmallLabeller};
use switchboard_core::frontdoor::thread::ThreadStore;
use switchboard_core::joblog::RowSource;
use switchboard_core::CoreError;

const MACHINE: &str = "strix-halo";

struct Fake(&'static str);
impl ChatTransport for Fake {
    fn post_json(&self, _url: &str, _body: &Value) -> Result<Value, CoreError> {
        Ok(
            json!({ "choices": [{"message": {"content": self.0}}], "usage": {"prompt_tokens": 12, "completion_tokens": 3} }),
        )
    }
    fn post_json_headers(
        &self,
        url: &str,
        _h: &[(String, String)],
        b: &Value,
    ) -> Result<Value, CoreError> {
        self.post_json(url, b)
    }
}

struct Spending(Mutex<Option<LabelSpent>>);
impl SmallLabeller for Spending {
    fn label(&self, _message: &str, _kinds: &[String]) -> Option<String> {
        None
    }
    fn take_spent(&self) -> Option<LabelSpent> {
        self.0.lock().unwrap().take()
    }
}

fn spent() -> LabelSpent {
    LabelSpent {
        service: "gemini".to_string(),
        model: "gemini-small".to_string(),
        tokens_in: Some(12),
        tokens_out: Some(3),
        cost_usd: Some(0.001),
    }
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("sb-label-costs-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn fleet(dir: &Path) -> FleetBridge {
    let stub = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fleet-stub");
    let root = dir.join("pipeline");
    for sub in ["tools/fleet", "answers"] {
        std::fs::create_dir_all(root.join(sub)).unwrap();
    }
    for file in [
        "tools/fleet/fleet.py",
        "answers/actions.json",
        "answers/budget.json",
    ] {
        std::fs::copy(stub.join(file), root.join(file)).unwrap();
    }
    let bf = root.join("answers/budget.json");
    let mut b: Value = serde_json::from_str(&std::fs::read_to_string(&bf).unwrap()).unwrap();
    b["qwen"] = json!({ "verdict": "on-pace", "stale": false });
    std::fs::write(&bf, b.to_string()).unwrap();
    let cfg = json!({ "machines": { MACHINE: { "qwen_capable": true, "qwen_model": "qwen3.8-27b", "qwen_server_url": "http://127.0.0.1:9/v1/models" } } });
    std::fs::write(root.join("tools/fleet/config.json"), cfg.to_string()).unwrap();
    FleetBridge::with_root(&root)
}

fn run_ask(dir: &Path, message: &str, dry_run: bool) -> Result<Asked, CoreError> {
    let env = |_: &str| None;
    let transport = || -> Box<dyn ChatTransport> { Box::new(Fake("A second checkout.")) };
    let small = Spending(Mutex::new(Some(spent())));
    let seams = Seams {
        machine: Some(MACHINE),
        small: Some(&small),
        env: &env,
        transport: &transport,
        qwen_up: &|_| false,
    };
    ask_on(
        &fleet(dir),
        &dir.join("data"),
        message,
        None,
        dry_run,
        &seams,
    )
}

#[test]
fn record_and_read_create_the_file_without_opening_a_thread() {
    let data = scratch("record").join("nested-data");
    record(&data, &spent(), 100).unwrap();
    record(&data, &spent(), 200).unwrap();
    let rows = read(&data).unwrap();
    assert_eq!(rows.len(), 2);
    for (row, id) in rows.iter().zip(["labelling-100", "labelling-200"]) {
        assert_eq!(row.id.as_deref(), Some(id));
        assert_eq!(row.role.as_deref(), Some("labeller"));
        assert_eq!(row.lane.as_deref(), Some("gemini"));
        assert_eq!(row.model.as_deref(), Some("gemini-small"));
        assert_eq!(
            (row.tokens_in, row.tokens_out, row.tokens, row.cost_usd),
            (Some(12), Some(3), Some(15), Some(0.001))
        );
        assert_eq!(row.source, RowSource::Chat);
        assert_eq!(
            (&row.handoff_id, &row.kind, &row.text, &row.outcome),
            (&None, &None, &None, &None)
        );
    }
    assert_eq!(
        std::fs::read_to_string(path(&data))
            .unwrap()
            .lines()
            .count(),
        2
    );
    assert!(!data.join("threads").exists());
}

#[test]
fn missing_tokens_out_and_missing_file() {
    let data = scratch("missing");
    assert!(read(&data).unwrap().is_empty());
    assert!(read(&data.join("nope")).unwrap().is_empty());
    record(
        &data,
        &LabelSpent {
            tokens_out: None,
            ..spent()
        },
        300,
    )
    .unwrap();
    assert_eq!(read(&data).unwrap()[0].tokens, None);
}

#[test]
fn damaged_line_and_unwritable_path() {
    let data = scratch("bad");
    record(&data, &spent(), 100).unwrap();
    let file = path(&data);
    let mut s = std::fs::read_to_string(&file).unwrap();
    s.push_str("not a row\n");
    std::fs::write(&file, s).unwrap();
    match read(&data).unwrap_err() {
        CoreError::Parse(msg) => assert!(
            msg.contains(LABEL_COSTS_FILE) && msg.contains("line 2"),
            "{msg}"
        ),
        other => panic!("{other:?}"),
    }
    let blocked = scratch("blocked");
    std::fs::create_dir_all(path(&blocked)).unwrap();
    match record(&blocked, &spent(), 100).unwrap_err() {
        CoreError::Io(msg) => assert!(msg.contains(&path(&blocked).display().to_string()), "{msg}"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn concurrent_records_keep_every_row() {
    let data = scratch("concurrent");
    std::thread::scope(|s| {
        for t in 0..2_i64 {
            let data = &data;
            s.spawn(move || {
                for i in 0..25_i64 {
                    record(data, &spent(), t * 100 + i).unwrap();
                }
            });
        }
    });
    assert_eq!(read(&data).unwrap().len(), 50);
}

#[test]
fn tally_label_routes_to_thread_or_file() {
    let t = scratch("tally-thread");
    tally_label(&t, &spent(), Some("chat-1"), 100).unwrap();
    assert!(!path(&t).exists());
    assert_eq!(
        ThreadStore::new(&t).read("chat-1").unwrap()[0]
            .role
            .as_deref(),
        Some("labeller")
    );
    let f = scratch("tally-file");
    tally_label(&f, &spent(), None, 200).unwrap();
    assert!(!f.join("threads").exists());
    assert_eq!(read(&f).unwrap().len(), 1);
}

#[test]
fn ask_on_logs_threadless_and_failed_asks_to_file() {
    let none = scratch("ask-none");
    assert_eq!(
        run_ask(&none, "ask Claude about worktrees", false)
            .unwrap()
            .reply
            .handoff_id,
        None
    );
    assert!(!none.join("data").join("threads").exists());
    assert_eq!(read(&none.join("data")).unwrap().len(), 1);

    let fail = scratch("ask-fail");
    assert!(matches!(
        run_ask(&fail, "", false).unwrap_err(),
        CoreError::Refused(_)
    ));
    assert_eq!(read(&fail.join("data")).unwrap().len(), 1);

    let with = scratch("ask-thread");
    let id = run_ask(&with, "what is a worktree", false)
        .unwrap()
        .reply
        .handoff_id
        .unwrap();
    assert!(!path(&with.join("data")).exists());
    assert!(ThreadStore::new(&with.join("data"))
        .read(&id)
        .unwrap()
        .iter()
        .any(|r| r.role.as_deref() == Some("labeller")));

    let dry = scratch("ask-dry");
    run_ask(&dry, "what is a worktree", true).unwrap();
    assert!(!dry.join("data").exists());
}
