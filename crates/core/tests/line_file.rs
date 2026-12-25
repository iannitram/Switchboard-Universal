//! The line-file module: read every line with its number, append whole lines, rewrite the whole
//! file. It takes no lock; the store that calls it does.

use std::path::PathBuf;
use std::sync::{Arc, Barrier};
use std::time::Duration;
use switchboard_core::line_file::{append, read, rewrite};
use switchboard_core::lock::FileLock;
use switchboard_core::CoreError;

fn data_dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sb-line-file-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn lines(of: &[&str]) -> Vec<String> {
    of.iter().map(|l| l.to_string()).collect()
}

fn numbered(of: &[(usize, &str)]) -> Vec<(usize, String)> {
    of.iter().map(|(n, l)| (*n, l.to_string())).collect()
}

#[test]
fn a_missing_file_reads_as_no_lines_and_an_appended_line_is_number_1() {
    let path = data_dir("missing").join("log.jsonl");
    assert_eq!(read(&path).unwrap(), vec![]);
    append(&path, &["a".into()]).unwrap();
    assert_eq!(read(&path).unwrap(), numbered(&[(1, "a")]));
}

#[test]
fn a_blank_line_is_given_with_its_number() {
    let path = data_dir("blank").join("log.jsonl");
    std::fs::write(&path, "a\n\nb\n").unwrap();
    assert_eq!(
        read(&path).unwrap(),
        numbered(&[(1, "a"), (2, ""), (3, "b")])
    );
}

#[test]
fn an_append_ends_each_line_with_a_newline_and_keeps_what_was_there() {
    let path = data_dir("append").join("log.jsonl");
    append(&path, &lines(&["a", "b"])).unwrap();
    append(&path, &lines(&["c"])).unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "a\nb\nc\n");
}

#[test]
fn an_append_makes_no_folder() {
    let folder = data_dir("no-folder").join("not-there");
    let path = folder.join("log.jsonl");
    let error = append(&path, &lines(&["a"])).unwrap_err();
    let CoreError::Io(text) = error else {
        panic!("not an Io error: {error:?}");
    };
    assert!(text.starts_with(&format!("{}: ", path.display())), "{text}");
    assert!(!folder.exists());
}

#[test]
fn two_writers_that_each_hold_the_lock_leave_whole_lines() {
    let path = data_dir("writers").join("log.jsonl");
    let start = Arc::new(Barrier::new(2));
    let running: Vec<_> = ["x", "y"]
        .into_iter()
        .map(|writer| {
            let (path, go) = (path.clone(), start.clone());
            std::thread::spawn(move || {
                go.wait();
                for n in 0..50 {
                    let _lock = FileLock::take(&path, Duration::from_secs(10)).unwrap();
                    append(&path, &[format!("{writer}{n}-{}", writer.repeat(200))]).unwrap();
                }
            })
        })
        .collect();
    for thread in running {
        thread.join().unwrap();
    }
    let mut got: Vec<String> = read(&path).unwrap().into_iter().map(|(_, l)| l).collect();
    got.sort();
    let mut want: Vec<String> = ["x", "y"]
        .iter()
        .flat_map(|w| (0..50).map(move |n| format!("{w}{n}-{}", w.repeat(200))))
        .collect();
    want.sort();
    assert_eq!(got, want);
}

#[test]
fn a_rewrite_leaves_the_given_lines_and_no_other_file() {
    let dir = data_dir("rewrite");
    let path = dir.join("log.jsonl");
    append(&path, &lines(&["old", "older", "oldest"])).unwrap();
    rewrite(&path, &lines(&["a", "b"])).unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "a\nb\n");
    let names: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(names, ["log.jsonl"]);
}

#[test]
fn a_folder_in_the_files_place_is_an_io_error_that_names_it() {
    let path = data_dir("folder").join("log.jsonl");
    std::fs::create_dir(&path).unwrap();
    let error = read(&path).unwrap_err();
    let CoreError::Io(text) = error else {
        panic!("not an Io error: {error:?}");
    };
    assert!(text.starts_with(&format!("{}: ", path.display())), "{text}");
}
