// Locked tests (R28): the structure of docs/code-map.md for the Tauri tree. Written under the owner ruling of 2026-11-26; a builder edits this file only where an issue names the edit under an owner ruling.
// `commands.rs` takes it in.

use std::fs;
use std::path::{Path, PathBuf};

const TREE: &str = "app/src-tauri/";
const STATUSES: [&str; 2] = ["present", "planned"];

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

// R1: the map from disk, with LF line ends.
fn code_map() -> String {
    fs::read_to_string(repo_root().join("docs/code-map.md"))
        .expect("docs/code-map.md is readable")
        .replace("\r\n", "\n")
}

// R2: the numbered lines outside fenced blocks, without the fence lines.
fn lines_outside_fences(map: &str) -> Vec<(usize, &str)> {
    let mut fenced = false;
    let mut lines = Vec::new();
    for (index, line) in map.lines().enumerate() {
        if line.starts_with("```") {
            fenced = !fenced;
        } else if !fenced {
            lines.push((index + 1, line));
        }
    }
    lines
}

// R3: the text between the 1st and 2nd backtick, the 3rd and 4th, and so on.
fn spans(line: &str) -> Vec<&str> {
    let parts: Vec<&str> = line.split('`').collect();
    let pairs = (parts.len() - 1) / 2;
    parts.into_iter().skip(1).step_by(2).take(pairs).collect()
}

// R4: a tree span starts with the tree prefix.
fn is_tree_span(span: &str) -> bool {
    span.starts_with(TREE)
}

// R5: an entry line starts with a backtick and its first span is a tree span.
fn is_entry_line(line: &str) -> bool {
    line.starts_with('`') && spans(line).first().is_some_and(|span| is_tree_span(span))
}

fn is_word_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

// R6: the first whole word `present` or `planned` on the line.
fn line_status(line: &str) -> Option<&str> {
    line.split(|c: char| !is_word_char(c))
        .find(|word| STATUSES.contains(word))
}

fn begins_with_status(field: &str) -> bool {
    STATUSES.iter().any(|status| {
        field
            .strip_prefix(status)
            .is_some_and(|rest| !rest.starts_with(is_word_char))
    })
}

#[test]
fn every_tauri_path_in_the_code_map_is_on_disk() {
    let root = repo_root();
    let map = code_map();
    let mut found = 0;
    let mut missing = Vec::new();
    for (number, line) in lines_outside_fences(&map) {
        for span in spans(line).into_iter().filter(|span| is_tree_span(span)) {
            found += 1;
            if line_status(line) == Some("planned") {
                continue;
            }
            let path = root.join(span);
            let on_disk = if span.ends_with('/') {
                path.is_dir()
            } else {
                path.exists()
            };
            if !on_disk {
                missing.push(format!("line {number}: {span}"));
            }
        }
    }
    assert!(found > 0, "the code map names no `{TREE}` path");
    assert!(
        missing.is_empty(),
        "paths in docs/code-map.md that are not on disk:\n{}",
        missing.join("\n")
    );
}

#[test]
fn every_tauri_entry_has_a_valid_status() {
    let map = code_map();
    let mut found = 0;
    let mut invalid = Vec::new();
    for (number, line) in lines_outside_fences(&map) {
        if !is_entry_line(line) {
            continue;
        }
        found += 1;
        if !line.split(" \u{b7} ").skip(1).any(begins_with_status) {
            invalid.push(format!("line {number}: {line}"));
        }
    }
    assert!(found > 0, "the code map has no `{TREE}` entry line");
    assert!(
        invalid.is_empty(),
        "entry lines in docs/code-map.md with no `present` or `planned` field:\n{}",
        invalid.join("\n")
    );
}

/// A `.rs`, `.ts`, `.tsx` or `.css` file that is not a test file.
fn is_source_file(path: &str) -> bool {
    [".rs", ".ts", ".tsx", ".css"]
        .iter()
        .any(|end| path.ends_with(end))
        && !["_tests.rs", ".test.ts", ".test.tsx"]
            .iter()
            .any(|end| path.ends_with(end))
}

/// The source files among `files` that no map line starts with.
fn unlisted_files(map: &str, files: &[String]) -> Vec<String> {
    files
        .iter()
        .filter(|file| is_source_file(file))
        .filter(|file| {
            let start = format!("`{file}`");
            !map.lines().any(|line| line.starts_with(&start))
        })
        .cloned()
        .collect()
}

/// Every file under the repo path `dir`, at any depth, with `/` separators.
fn files_under(dir: &str) -> Vec<String> {
    let mut files = Vec::new();
    for entry in fs::read_dir(repo_root().join(dir)).expect("the source tree reads") {
        let entry = entry.expect("a directory entry reads");
        let path = format!("{dir}/{}", entry.file_name().to_string_lossy());
        if entry.path().is_dir() {
            files.extend(files_under(&path));
        } else {
            files.push(path);
        }
    }
    files.sort();
    files
}

#[test]
fn every_tauri_source_file_has_a_code_map_line() {
    let files = files_under("app/src-tauri/src");
    assert!(
        files.iter().any(|file| is_source_file(file)),
        "no source file under app/src-tauri/src"
    );
    let unlisted = unlisted_files(&code_map(), &files);
    assert!(
        unlisted.is_empty(),
        "no line in docs/code-map.md for these files; for each add a line `path` \u{b7} status \u{b7} one sentence:\n{}",
        unlisted.join("\n")
    );
}

#[test]
fn the_every_file_check_bites() {
    let map = "`app/src-tauri/src/listed.rs` \u{b7} present \u{b7} beside `app/src-tauri/src/later.rs`.\r\n\
               `app/src-tauri/src/dir/` \u{b7} present \u{b7} a directory.\n\
               `app/src-tauri/src/soon.rs` \u{b7} planned \u{b7} not written.\n";
    let files = [
        "listed.rs",
        "missing.rs",
        "later.rs",
        "dir/inside.rs",
        "x_tests.rs",
        "x.test.tsx",
        "font.ttf",
    ]
    .map(|name| format!("app/src-tauri/src/{name}"));
    assert_eq!(
        unlisted_files(map, &files),
        ["missing.rs", "later.rs", "dir/inside.rs"].map(|name| format!("app/src-tauri/src/{name}"))
    );
}
