//! REP-1, FD-2, FD-11: threadless labelling costs in `read::reports::load` and `ReportsAnswer`.

use serde_json::json;
use std::path::{Path, PathBuf};
use switchboard_core::fleet::FleetBridge;
use switchboard_core::frontdoor::label_costs::{self, record};
use switchboard_core::frontdoor::labeller::LabelSpent;
use switchboard_core::frontdoor::thread::ThreadStore;
use switchboard_core::joblog::{JobRow, RowSource};
use switchboard_core::read::reports::{load, ReportsRead};
use switchboard_core::reports::{
    from_labelling, Filter, ReportsAnswer, LABELLING_ID, LABELLING_NOT_CHECKED, LABELLING_TITLE,
};

fn scratch(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sb-readrl-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    let done = d.join("state").join("jobs").join("done");
    std::fs::create_dir_all(&done).unwrap();
    std::fs::create_dir_all(d.join("pipeline")).unwrap();
    for (id, outcome) in [("job-a", "passed"), ("job-b", "failed")] {
        std::fs::write(
            done.join(format!("{id}.json")),
            format!(r#"{{"id":"{id}","outcome":"{outcome}"}}"#),
        )
        .unwrap();
    }
    ThreadStore::new(&d.join("data"))
        .append(
            "chat-good",
            &JobRow {
                handoff_id: Some("chat-good".to_string()),
                rating: Some("up".to_string()),
                source: RowSource::Chat,
                ..JobRow::default()
            },
        )
        .unwrap();
    d
}

fn read(dir: &Path, data: Option<&Path>, filter: Option<&Filter>) -> ReportsRead {
    load(
        &FleetBridge::with_root(&dir.join("pipeline")),
        Some(dir.join("state").as_os_str()),
        data,
        filter,
    )
    .unwrap()
}

fn ids(read: &ReportsRead) -> Vec<&str> {
    let mut ids: Vec<&str> = read.reports.iter().map(|r| r.id.as_str()).collect();
    ids.sort();
    ids
}

fn spent(service: &str, ti: u64, to: u64, cost_usd: Option<f64>) -> LabelSpent {
    LabelSpent {
        service: service.to_string(),
        model: format!("{service}-small"),
        tokens_in: Some(ti),
        tokens_out: Some(to),
        cost_usd,
    }
}

#[test]
fn from_labelling_summarizes_rows_and_none_when_empty() {
    assert_eq!(from_labelling(&[]), None);
    let rows = vec![
        label_costs::row(&spent("gemini", 12, 3, Some(0.001)), 100),
        label_costs::row(&spent("deepseek", 15, 5, Some(0.002)), 200),
    ];
    let r = from_labelling(&rows).unwrap();
    assert_eq!(
        (r.id.as_str(), r.title.as_deref(), r.outcome.as_str()),
        (LABELLING_ID, Some(LABELLING_TITLE), "not recorded")
    );
    assert_eq!(
        (
            r.project,
            r.at,
            r.cost.pool.as_deref(),
            r.cost.tokens,
            r.cost.seconds
        ),
        (None, None, Some("deepseek"), Some(35), None)
    );
    assert!((r.cost.usd.unwrap() - 0.003).abs() < 1e-9);
    assert!(r.checked.is_empty() && r.moves.is_empty());
    assert_eq!(r.not_checked, vec![LABELLING_NOT_CHECKED]);
    assert_eq!(
        from_labelling(&[label_costs::row(&spent("gemini", 12, 3, None), 300)])
            .unwrap()
            .cost
            .usd,
        None
    );
}

#[test]
fn load_appends_labelling_last_and_filters() {
    let dir = scratch("load");
    let data = dir.join("data");
    record(&data, &spent("gemini", 12, 3, Some(0.001)), 100).unwrap();
    record(&data, &spent("gemini", 15, 5, Some(0.002)), 200).unwrap();
    let all = read(&dir, Some(&data), None);
    assert_eq!(ids(&all), ["chat-good", "job-a", "job-b", "labelling"]);
    assert_eq!(all.reports.last().unwrap().id, "labelling");
    assert!(all.warnings().is_empty());
    assert_eq!(
        ids(&read(
            &dir,
            Some(&data),
            Some(&Filter {
                outcome: Some("failed".to_string()),
                ..Filter::default()
            })
        )),
        ["job-b"]
    );
    assert_eq!(
        ids(&read(
            &dir,
            Some(&data),
            Some(&Filter {
                pool: Some("gemini".to_string()),
                ..Filter::default()
            })
        )),
        ["labelling"]
    );
    assert_eq!(ids(&read(&dir, None, None)), ["job-a", "job-b"]);
}

#[test]
fn damaged_file_warns_and_keeps_other_reports() {
    let dir = scratch("damaged");
    let data = dir.join("data");
    std::fs::write(label_costs::path(&data), "not a row\n").unwrap();
    let r = read(&dir, Some(&data), None);
    assert_eq!(ids(&r), ["chat-good", "job-a", "job-b"]);
    assert!(r.labelling.as_deref().unwrap().contains("line 1"));
    assert_eq!(r.warnings().last().unwrap().file, "labelling costs");
}

#[test]
fn reports_answer_serializes_labelling_only_when_some() {
    let none = ReportsAnswer {
        reports: Vec::new(),
        warnings: Vec::new(),
        labelling: None,
    };
    assert_eq!(
        serde_json::to_value(&none).unwrap(),
        json!({"reports": [], "warnings": []})
    );
    let some = ReportsAnswer {
        reports: Vec::new(),
        warnings: Vec::new(),
        labelling: Some("bad".to_string()),
    };
    assert_eq!(serde_json::to_value(&some).unwrap()["labelling"], "bad");
}
