// Tests for the sky the `sky` command answers with the fleet ledger's jobs in flight (SKY-4,
// #343), through `sky_at`, the function the command calls. `commands.rs` takes this file in
// with `#[cfg(test)] #[path = "sky_ledger_tests.rs"] mod sky_ledger_tests;`.
use super::*;
use serde_json::json;

const NOW: UnixSeconds = 1_800_000_000;
const START: &str = "{\"event\":\"start\",\"id\":\"owner/alpha#3\",\"lane\":\"qwen\",\"model\":\"q3\",\"machine\":\"m1\",\"attempt\":2}\n";

/// A fresh folder for one test, under the system temp folder.
fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "switchboard-app-sky-ledger-{}-{name}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// The folders of one test: settings naming a pipeline repo, a fleet state folder whose
/// ledger file `m1.jsonl` holds `ledger`, and a data folder with `owner/alpha`'s open #3.
struct Setup {
    settings: PathBuf,
    state: PathBuf,
    data: PathBuf,
}

fn setup(name: &str, ledger: &[u8]) -> Setup {
    let dir = scratch(name);
    let pipeline = dir.join("pipeline");
    std::fs::create_dir_all(&pipeline).unwrap();
    let state = dir.join("fleet-state");
    std::fs::create_dir_all(state.join("ledger")).unwrap();
    std::fs::write(state.join("ledger").join("m1.jsonl"), ledger).unwrap();
    let settings_path = dir.join("settings.json");
    settings::save(
        &settings_path,
        &Settings {
            pipeline_repo: Some(pipeline),
            ..Settings::default()
        },
    )
    .unwrap();
    let data = dir.join("data");
    let snap = switchboard_core::github::RepoSnapshot {
        repo: "owner/alpha".to_string(),
        issues: vec![switchboard_core::github::Issue {
            number: 3,
            title: "Three".to_string(),
            state: "open".to_string(),
            labels: vec!["feature:core".to_string()],
            ..Default::default()
        }],
        roadmap_md: Some("features:\n- core: The core (release: 1.0)\n".to_string()),
        ..Default::default()
    };
    switchboard_core::github::snapshot::SnapshotStore::new(&data)
        .save(&snap)
        .unwrap();
    Setup {
        settings: settings_path,
        state,
        data,
    }
}

/// `sky_at` over `s`: alpha#3 as the sky draws it, and the warnings beside it.
fn star(s: &Setup) -> (serde_json::Value, Vec<Warning>) {
    let answer =
        sky_at(&s.settings, Some(s.state.as_os_str()), &s.data, NOW).expect("the sky loads");
    let sky = serde_json::to_value(answer.model.expect("a snapshot")).unwrap();
    let star = sky["constellations"][0]["features"][0]["stars"][0].clone();
    assert_eq!(star["number"], json!(3), "{star}");
    (star, answer.warnings)
}

#[test]
fn the_sky_shows_the_job_in_flight_that_the_ledger_names() {
    let (star, warnings) = star(&setup("inflight", START.as_bytes()));
    assert_eq!(star["inFlight"], json!(true), "{star}");
    assert_eq!(star["job"], json!("qwen q3 on m1, attempt 2"), "{star}");
    assert!(warnings.is_empty(), "{warnings:?}");
}

#[test]
fn no_pipeline_repo_in_the_settings_is_the_sky_with_no_job_and_no_error() {
    let s = setup("unset", START.as_bytes());
    std::fs::remove_file(&s.settings).unwrap();
    let (star, warnings) = star(&s);
    assert_eq!(star["inFlight"], json!(false), "{star}");
    assert!(warnings.is_empty(), "{warnings:?}");
}

#[test]
fn a_ledger_that_is_not_utf8_still_gives_the_sky_without_jobs() {
    // Before #349 `read_ledger` fails on such a file (a warning); since #349 it reads the
    // bad bytes as a line that is no event. Either way the sky shows, with no job.
    let (star, warnings) = star(&setup("badledger", &[0xff, 0xfe, 0xfd, b'\n']));
    assert_eq!(star["inFlight"], json!(false), "{star}");
    assert_eq!(star["job"], json!(null), "{star}");
    assert!(warnings.is_empty(), "{warnings:?}");
}

#[test]
fn a_settings_file_that_does_not_read_still_gives_the_sky_without_jobs_and_says_why() {
    let s = setup("badsettings", START.as_bytes());
    std::fs::write(&s.settings, "{trunc").unwrap();
    let (star, warnings) = star(&s);
    assert_eq!(star["inFlight"], json!(false), "{star}");
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(warnings[0].file.contains("settings.json"), "{warnings:?}");
}

#[test]
fn the_sky_command_answers_the_models_own_fields_with_the_warnings_beside_them() {
    let s = setup("reply", START.as_bytes());
    std::fs::write(&s.settings, "{trunc").unwrap();
    let answer = sky_at(&s.settings, Some(s.state.as_os_str()), &s.data, NOW).unwrap();
    let reply = SkyReply {
        model: answer.model.expect("a snapshot"),
        warnings: answer.warnings,
    };
    let reply = serde_json::to_value(&reply).unwrap();
    let keys: Vec<&String> = reply.as_object().unwrap().keys().collect();
    assert_eq!(
        keys,
        [
            "ageMinutes",
            "priorityAgeDays",
            "constellations",
            "warnings"
        ]
    );
    assert_eq!(reply["constellations"][0]["repo"], json!("owner/alpha"));
    let file = reply["warnings"][0]["file"].as_str().unwrap();
    assert!(file.contains("settings.json"), "{reply}");
}
