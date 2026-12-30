// Tests for `fleet_errors_reply` reading `read::errors::recorded` alone (CORE-2).
// Snapshot warnings stay inside each view that reads snapshots, never in the error banner.
use super::*;
use switchboard_core::fleet::FleetErrorReason;

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("sb-errbanner-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn fleet_error(n: u32) -> CoreError {
    CoreError::Fleet(FleetError {
        command: vec!["python3".into(), "fleet.py".into(), format!("call-{n}")],
        exit_code: Some(3),
        stderr: format!("boom {n}\n"),
        reason: FleetErrorReason::Exit,
        undo_note: None,
    })
}

fn state(dir: &Path, data: PathBuf) -> AppState {
    let app = AppState::new(dir.join("settings.json"));
    app.keep_errors_in(data);
    app
}

fn record(state: &AppState, err: &CoreError) {
    if let Some(filing) = record_fleet_error(state, err) {
        let _ = filing.join();
    }
}

fn commands(rows: &[FleetErrorRow]) -> Vec<String> {
    rows.iter().map(|r| r.command[2].clone()).collect()
}

#[test]
fn a_corrupt_snapshot_adds_no_warning_to_the_banner() {
    let dir = scratch("corrupt-snap");
    let data = dir.join("data");
    let app = state(&dir, data.clone());
    record(&app, &fleet_error(1));
    let snaps = data.join("snapshot");
    std::fs::create_dir_all(&snaps).unwrap();
    std::fs::write(snaps.join("owner__repo.json"), "{not valid json").unwrap();

    let reply = fleet_errors_reply(&app);
    assert_eq!(commands(&reply.errors), ["call-1"]);
    assert!(reply.warnings.is_empty(), "{:?}", reply.warnings);
}

#[test]
fn a_damaged_errors_line_reports_one_warning_naming_the_errors_file() {
    let dir = scratch("damaged-line");
    let data = dir.join("data");
    let app = state(&dir, data.clone());
    record(&app, &fleet_error(1));
    let file = data.join("fleet-errors.jsonl");
    let mut text = std::fs::read_to_string(&file).unwrap();
    text.push_str("{not a record\n");
    std::fs::write(&file, text).unwrap();

    let value = serde_json::to_value(fleet_errors_reply(&app)).unwrap();
    let mut keys: Vec<&String> = value.as_object().unwrap().keys().collect();
    keys.sort();
    assert_eq!(keys, ["errors", "warnings"]);
    assert_eq!(value["errors"].as_array().unwrap().len(), 1);
    assert_eq!(value["warnings"].as_array().unwrap().len(), 1);
    assert_eq!(value["warnings"][0]["file"], file.display().to_string());
}

#[test]
fn a_snapshot_file_instead_of_a_folder_adds_no_warning_and_keeps_errors() {
    let dir = scratch("snap-is-file");
    let data = dir.join("data");
    record(&state(&dir, data.clone()), &fleet_error(1));
    std::fs::write(data.join("snapshot"), "a file where the folder should be").unwrap();

    let reply = fleet_errors_reply(&state(&dir, data));
    assert_eq!(commands(&reply.errors), ["call-1"]);
    assert!(reply.warnings.is_empty(), "{:?}", reply.warnings);
}
