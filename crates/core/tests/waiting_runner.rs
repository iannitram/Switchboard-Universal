//! WAIT-1 (#571): a runner's open owner steps are Waiting on you items.

use std::path::PathBuf;

use switchboard_core::read::waiting::load;
use switchboard_core::runner::waiting::{RunnerItems, WaitingItem};
use switchboard_core::waiting::{load_at, runner_items, Item, LocalItems, Source};

/// 2026-11-08T07:00:00Z
const NOW: i64 = 1_794_121_200;

fn data_dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sb-571-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("waiting")).unwrap();
    d
}

fn step(id: &str, unit: &str, opened: i64, answer: Option<&str>) -> WaitingItem {
    WaitingItem {
        id: id.to_string(),
        spec: "roadmap-run".to_string(),
        step: "agree-spec".to_string(),
        unit: unit.to_string(),
        needs: "Agree the spec".to_string(),
        why: "The plan is built from it.".to_string(),
        choices: vec!["agree".to_string(), "change".to_string()],
        recommended: "agree".to_string(),
        opened,
        answer: answer.map(str::to_string),
        answered: answer.map(|_| opened + 1),
    }
}

fn write_steps(data: &std::path::Path, steps: &[WaitingItem]) {
    let path = RunnerItems::new(data).path().to_path_buf();
    std::fs::write(path, serde_json::to_string(steps).unwrap()).unwrap();
}

fn local_item(what: &str, since: i64) -> Item {
    Item {
        what: what.to_string(),
        why: "w".to_string(),
        source: Source::PoolEdit {
            pool: what.to_string(),
        },
        link: String::new(),
        action: "Open".to_string(),
        since,
    }
}

fn whats(items: &[Item]) -> Vec<&str> {
    items.iter().map(|i| i.what.as_str()).collect()
}

#[test]
fn an_open_step_is_an_item_newest_first_and_an_answered_one_is_not() {
    let data = data_dir("open");
    write_steps(
        &data,
        &[
            step("wi-1", "owner/done", 150, Some("agree")),
            step("wi-2", "owner/demo", 200, None),
        ],
    );
    let local = LocalItems::new(&data);
    local.add(local_item("older", 100)).unwrap();
    local.add(local_item("newer", 300)).unwrap();

    let items = load_at(&data, NOW).unwrap();
    assert_eq!(
        whats(&items),
        ["newer", "owner/demo: Agree the spec", "older"]
    );
    let path = RunnerItems::new(&data).path().display().to_string();
    assert_eq!(
        items[1],
        Item {
            what: "owner/demo: Agree the spec".to_string(),
            why: "The plan is built from it. Choices: agree, change; recommended agree."
                .to_string(),
            source: Source::RunnerStep {
                id: "wi-2".to_string()
            },
            link: path,
            action: "Open the runner item".to_string(),
            since: 200,
        }
    );
    assert_eq!(load(&data, NOW).unwrap().items, items);
}

#[test]
fn a_runner_item_alone_is_something_read() {
    let data = data_dir("alone");
    write_steps(&data, &[step("wi-1", "owner/demo", 200, None)]);
    let answer = load(&data, NOW).unwrap();
    assert!(!answer.nothing_read);
    assert_eq!(whats(&answer.items), ["owner/demo: Agree the spec"]);
}

#[test]
fn only_answered_steps_are_nothing_read_and_nothing_is_written() {
    let data = data_dir("answered");
    assert!(runner_items(&data).is_empty());
    assert!(!RunnerItems::new(&data).path().exists());
    write_steps(&data, &[step("wi-1", "owner/demo", 200, Some("agree"))]);
    let answer = load(&data, NOW).unwrap();
    assert!(answer.nothing_read);
    assert!(answer.items.is_empty());
}

#[test]
fn a_corrupt_file_is_one_item_naming_it_and_the_others_still_show() {
    let data = data_dir("corrupt");
    let path = RunnerItems::new(&data).path().to_path_buf();
    std::fs::write(&path, "[1, 2").unwrap();
    LocalItems::new(&data).add(local_item("kept", 100)).unwrap();

    let answer = load(&data, NOW).unwrap();
    assert_eq!(whats(&answer.items), ["Check the runner items", "kept"]);
    let item = &answer.items[0];
    let name = path.display().to_string();
    assert_eq!(item.link, name);
    assert!(item.why.contains(&name), "{}", item.why);
    assert_eq!(item.since, NOW);
    assert_eq!(load_at(&data, NOW).unwrap(), answer.items);
}
