//! Locked tests (R28): the structure of docs/code-map.md for the CLI tree. Written under the owner ruling of 2026-11-26; a builder edits this file only where an issue names the edit under an owner ruling.

use std::path::{Path, PathBuf};

const TREE: &str = "crates/cli/";

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// R1: the map as it is on disk, with `\n` line ends.
fn code_map() -> String {
    std::fs::read_to_string(root().join("docs/code-map.md"))
        .expect("the code map reads")
        .replace("\r\n", "\n")
}

/// R2: the lines outside fenced blocks, each with its 1-based number.
fn unfenced(map: &str) -> Vec<(usize, &str)> {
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

/// R3: the text between each pair of backticks.
fn spans(line: &str) -> Vec<&str> {
    let parts: Vec<&str> = line.split('`').collect();
    (1..parts.len().saturating_sub(1))
        .step_by(2)
        .map(|index| parts[index])
        .collect()
}

/// R4: the spans that start with the tree prefix.
fn tree_spans(line: &str) -> Vec<&str> {
    spans(line)
        .into_iter()
        .filter(|span| span.starts_with(TREE))
        .collect()
}

/// R5: a line that starts with a backtick and whose first span is a tree span.
fn is_entry(line: &str) -> bool {
    line.starts_with('`') && spans(line).first().is_some_and(|s| s.starts_with(TREE))
}

fn is_word_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// R6: the first whole word `present` or `planned` on the line.
fn line_status(line: &str) -> Option<&'static str> {
    ["present", "planned"]
        .into_iter()
        .filter_map(|word| {
            line.match_indices(word)
                .find(|(at, _)| {
                    !line[..*at].chars().next_back().is_some_and(is_word_char)
                        && !line[at + word.len()..]
                            .chars()
                            .next()
                            .is_some_and(is_word_char)
                })
                .map(|(at, _)| (at, word))
        })
        .min()
        .map(|(_, word)| word)
}

fn on_disk(path: &str) -> bool {
    let full = root().join(path);
    if path.ends_with('/') {
        full.is_dir()
    } else {
        full.exists()
    }
}

#[test]
fn every_cli_path_in_the_code_map_is_on_disk() {
    let map = code_map();
    let mut seen = 0;
    let mut missing = Vec::new();
    for (number, line) in unfenced(&map) {
        for span in tree_spans(line) {
            seen += 1;
            if line_status(line) != Some("planned") && !on_disk(span) {
                missing.push(format!("line {number}: {span}"));
            }
        }
    }
    assert!(seen > 0, "no {TREE} span in docs/code-map.md");
    assert!(missing.is_empty(), "not on disk:\n{}", missing.join("\n"));
}

#[test]
fn every_cli_entry_has_a_valid_status() {
    let map = code_map();
    let mut seen = 0;
    let mut bad = Vec::new();
    for (number, line) in unfenced(&map) {
        if !is_entry(line) {
            continue;
        }
        seen += 1;
        let has_status_field = line.split(" \u{b7} ").skip(1).any(|field| {
            ["present", "planned"].into_iter().any(|word| {
                field
                    .strip_prefix(word)
                    .is_some_and(|rest| !rest.chars().next().is_some_and(is_word_char))
            })
        });
        if !has_status_field {
            bad.push(format!("line {number}: {line}"));
        }
    }
    assert!(seen > 0, "no {TREE} entry line in docs/code-map.md");
    assert!(bad.is_empty(), "no status:\n{}", bad.join("\n"));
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
    for entry in std::fs::read_dir(root().join(dir)).expect("the source tree reads") {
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
fn every_cli_source_file_has_a_code_map_line() {
    let files = files_under("crates/cli/src");
    assert!(
        files.iter().any(|file| is_source_file(file)),
        "no source file under crates/cli/src"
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
    let map =
        "`crates/cli/src/listed.rs` \u{b7} present \u{b7} beside `crates/cli/src/later.rs`.\r\n\
               `crates/cli/src/dir/` \u{b7} present \u{b7} a directory.\n\
               `crates/cli/src/soon.rs` \u{b7} planned \u{b7} not written.\n";
    let files = [
        "listed.rs",
        "missing.rs",
        "later.rs",
        "dir/inside.rs",
        "x_tests.rs",
        "x.test.tsx",
        "font.ttf",
    ]
    .map(|name| format!("crates/cli/src/{name}"));
    assert_eq!(
        unlisted_files(map, &files),
        ["missing.rs", "later.rs", "dir/inside.rs"].map(|name| format!("crates/cli/src/{name}"))
    );
}
