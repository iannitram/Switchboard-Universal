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

/// Entry lines of all four trees, outside fenced blocks, each with its number.
fn all_tree_entries(map: &str) -> Vec<(usize, &str)> {
    unfenced(map)
        .into_iter()
        .filter(|(_, line)| line.starts_with("`crates/") || line.starts_with("`app/"))
        .collect()
}

fn over_long_entry_lines(map: &str) -> Vec<String> {
    all_tree_entries(map)
        .into_iter()
        .filter(|(_, line)| line.len() > 400)
        .map(|(number, line)| {
            let path = spans(line).first().copied().unwrap_or(line);
            format!("line {number}: {path} is {} bytes", line.len())
        })
        .collect()
}

fn entry_lines_with_an_issue_number(map: &str) -> Vec<String> {
    all_tree_entries(map)
        .into_iter()
        .filter(|(_, line)| {
            line.as_bytes()
                .windows(2)
                .any(|pair| pair[0] == b'#' && pair[1].is_ascii_digit())
        })
        .map(|(number, line)| {
            let path = spans(line).first().copied().unwrap_or(line);
            format!("line {number}: {path}")
        })
        .collect()
}

#[test]
fn no_code_map_entry_line_is_over_400_bytes() {
    let long = over_long_entry_lines(&code_map());
    assert!(
        long.is_empty(),
        "over 400 bytes; shorten the line and move the detail to the file's header comment:\n{}",
        long.join("\n")
    );
}

#[test]
fn the_400_byte_guard_bites() {
    let head = "`crates/core/src/a.rs` \u{b7} present \u{b7} ";
    let fits = format!("{head}{}", "x".repeat(400 - head.len()));
    let long = format!("{fits}x");
    let listed = format!("- {}", "x".repeat(399));
    assert_eq!((fits.len(), long.len(), listed.len()), (400, 401, 401));
    let map = format!("{fits}\r\n{listed}\n```\n{long}\n```\n{long}\n");
    assert_eq!(
        over_long_entry_lines(&map),
        ["line 6: crates/core/src/a.rs is 401 bytes"]
    );
}

#[test]
fn no_code_map_entry_line_holds_an_issue_number() {
    let numbered = entry_lines_with_an_issue_number(&code_map());
    assert!(
        numbered.is_empty(),
        "remove the issue number (CHANGELOG holds history):\n{}",
        numbered.join("\n")
    );
}

#[test]
fn the_issue_number_guard_bites() {
    let map = "`app/src/a.ts` \u{b7} present \u{b7} see #123.\n\
               `crates/cli/src/b.rs` \u{b7} present \u{b7} see #N.\n\
               - reuses #123\n```\n`app/src/c.ts` #123\n```\n";
    assert_eq!(
        entry_lines_with_an_issue_number(map),
        ["line 1: app/src/a.ts"]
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
fn every_core_source_file_has_a_code_map_line() {
    let files = files_under("crates/core/src");
    assert!(
        files.iter().any(|file| is_source_file(file)),
        "no source file under crates/core/src"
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
        "`crates/core/src/listed.rs` \u{b7} present \u{b7} beside `crates/core/src/later.rs`.\r\n\
               `crates/core/src/dir/` \u{b7} present \u{b7} a directory.\n\
               `crates/core/src/soon.rs` \u{b7} planned \u{b7} not written.\n";
    let files = [
        "listed.rs",
        "missing.rs",
        "later.rs",
        "dir/inside.rs",
        "x_tests.rs",
        "x.test.tsx",
        "font.ttf",
    ]
    .map(|name| format!("crates/core/src/{name}"));
    assert_eq!(
        unlisted_files(map, &files),
        ["missing.rs", "later.rs", "dir/inside.rs"].map(|name| format!("crates/core/src/{name}"))
    );
}
