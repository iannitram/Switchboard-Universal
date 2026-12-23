//! Locked tests (R28): the structure of docs/code-map.md for the core tree. Written under the owner ruling of 2026-11-26; a builder edits this file only where an issue names the edit under an owner ruling.

use std::path::{Path, PathBuf};

use switchboard_core::sky::codemap::{modules, reuses};

const TREE: &str = "crates/core/";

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

/// The raw lines after the first `header` line while they start with `- `.
fn block<'a>(map: &'a str, header: &str) -> Vec<&'a str> {
    let (number, _) = unfenced(map)
        .into_iter()
        .find(|(_, line)| line.trim_end() == header)
        .unwrap_or_else(|| panic!("no `{header}` line"));
    map.lines()
        .skip(number)
        .take_while(|line| line.starts_with("- "))
        .collect()
}

#[test]
fn the_code_map_backticks_pair_up() {
    let map = code_map();
    for (number, line) in unfenced(&map) {
        assert!(
            line.matches('`').count() % 2 == 0,
            "docs/code-map.md line {number} has an odd number of backticks"
        );
    }
}

#[test]
fn every_core_path_in_the_code_map_is_on_disk() {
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
fn every_core_entry_has_a_valid_status() {
    let map = code_map();
    let mut seen = 0;
    let mut bad = Vec::new();
    for (number, line) in unfenced(&map) {
        if !is_entry(line) {
            continue;
        }
        seen += 1;
        let valid = line.split(" \u{b7} ").skip(1).any(|field| {
            ["present", "planned"].into_iter().any(|word| {
                field
                    .strip_prefix(word)
                    .is_some_and(|rest| !rest.chars().next().is_some_and(is_word_char))
            })
        });
        if !valid {
            bad.push(format!("line {number}: {line}"));
        }
    }
    assert!(seen > 0, "no {TREE} entry line in docs/code-map.md");
    assert!(bad.is_empty(), "no valid status:\n{}", bad.join("\n"));
}

#[test]
fn the_modules_block_parses_and_its_paths_are_on_disk() {
    let map = code_map();
    let raw = block(&map, "modules:");
    let rows = modules(&map);
    assert!(!rows.is_empty(), "no modules: row");
    assert_eq!(rows.len(), raw.len(), "one row per modules: line");
    for (row, line) in rows.iter().zip(raw) {
        assert!(
            !row.node.is_empty()
                && row
                    .node
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'),
            "bad node: {line}"
        );
        assert!(!row.path.is_empty(), "empty path: {line}");
        assert!(
            row.status == "present" || row.status == "planned",
            "bad status: {line}"
        );
        assert_eq!(
            format!("- {}: {} ({})", row.node, row.path, row.status),
            line
        );
        if row.status == "present" {
            assert!(on_disk(&row.path), "not on disk: {line}");
        }
    }
}

#[test]
fn the_reuses_block_parses() {
    let map = code_map();
    let raw = block(&map, "reuses:");
    let rows = reuses(&map);
    assert!(!rows.is_empty(), "no reuses: row");
    assert_eq!(rows.len(), raw.len(), "one row per reuses: line");
    for (row, line) in rows.iter().zip(raw) {
        assert!(
            !row.repo.is_empty() && !row.repo.chars().any(char::is_whitespace),
            "bad repo: {line}"
        );
        assert!(!row.what.is_empty(), "empty what: {line}");
        assert_eq!(format!("- {}: {}", row.repo, row.what), line);
    }
}

#[test]
fn the_updated_line_is_a_date() {
    let map = code_map();
    let date = unfenced(&map)
        .into_iter()
        .find_map(|(_, line)| line.strip_prefix("Updated:"))
        .expect("an `Updated:` line")
        .trim();
    let shaped = date.len() == 10
        && date.bytes().enumerate().all(|(index, byte)| {
            if index == 4 || index == 7 {
                byte == b'-'
            } else {
                byte.is_ascii_digit()
            }
        });
    assert!(shaped, "`Updated:` is not YYYY-MM-DD: {date}");
    let month: u32 = date[5..7].parse().expect("a month number");
    let day: u32 = date[8..].parse().expect("a day number");
    assert!(
        (1..=12).contains(&month) && (1..=31).contains(&day),
        "`Updated:` is not a date: {date}"
    );
}
