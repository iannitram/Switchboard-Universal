use std::path::PathBuf;
use std::sync::Arc;
use switchboard_core::lock::{rename_retrying, run_tag, write_whole};
use switchboard_core::CoreError;

fn temp_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("sb-craft-atomic-{label}-{}", run_tag()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn write_whole_replaces_atomically_and_leaves_no_staging_files() {
    let dir = temp_dir("replace");
    let target = dir.join("state.json");
    write_whole(&target, b"{\"v\":1}\n").unwrap();
    assert_eq!(std::fs::read(&target).unwrap(), b"{\"v\":1}\n");

    write_whole(&target, b"{\"v\":222}\n").unwrap();
    assert_eq!(std::fs::read(&target).unwrap(), b"{\"v\":222}\n");

    let entries: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(entries, vec!["state.json"]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn write_whole_names_target_when_parent_directory_is_missing() {
    let dir = temp_dir("missing-parent");
    let target = dir.join("does-not-exist").join("state.json");
    let err = write_whole(&target, b"hi").unwrap_err();
    assert!(matches!(err, CoreError::Io(_)), "{err:?}");
    assert!(
        err.to_string().contains("state.json"),
        "expected target path in error: {err}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn write_whole_handles_heavy_concurrent_replacements() {
    let dir = temp_dir("concurrent");
    let target = Arc::new(dir.join("shared.json"));
    write_whole(&target, b"{\"init\":true}\n").unwrap();

    let mut handles = Vec::new();
    for worker in 0..8 {
        let target = Arc::clone(&target);
        handles.push(std::thread::spawn(move || {
            for turn in 0..20 {
                let body = format!("{{\"worker\":{worker},\"turn\":{turn}}}\n");
                write_whole(&target, body.as_bytes()).unwrap();
            }
        }));
    }
    for h in handles {
        h.join().unwrap();
    }

    let final_text = std::fs::read_to_string(&*target).unwrap();
    let parsed: serde_json::Value = serde_json::from_str(&final_text).unwrap();
    assert!(parsed.get("worker").is_some());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn rename_retrying_moves_file_and_directory_through_craft_atomic() {
    let dir = temp_dir("rename");
    let src_file = dir.join("a.txt");
    let dst_file = dir.join("b.txt");
    std::fs::write(&src_file, b"payload").unwrap();
    rename_retrying(&src_file, &dst_file).unwrap();
    assert!(!src_file.exists());
    assert_eq!(std::fs::read(&dst_file).unwrap(), b"payload");

    let src_dir = dir.join("from_dir");
    let dst_dir = dir.join("to_dir");
    std::fs::create_dir_all(&src_dir).unwrap();
    std::fs::write(src_dir.join("inner"), b"ok").unwrap();
    rename_retrying(&src_dir, &dst_dir).unwrap();
    assert_eq!(std::fs::read(dst_dir.join("inner")).unwrap(), b"ok");

    let _ = std::fs::remove_dir_all(&dir);
}
