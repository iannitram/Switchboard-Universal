//! Symbol fence verifier for Rust and TypeScript/TSX exports (`local-only`).

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ExportedSymbol {
    pub kind: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SymbolFence {
    pub protected_symbols: Vec<String>,
    pub allowed_new_symbols: Option<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SymbolViolationKind {
    RemovedProtected,
    UnauthorizedAddition,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SymbolViolation {
    pub path: String,
    pub symbol: String,
    pub kind: SymbolViolationKind,
    pub reason: String,
}

/// Checks if `source[i..]` starts a Rust character literal (e.g. `'x'`, `'"'`, `'\n'`, `'\u{1f600}'`)
/// rather than a Rust lifetime (`'a`, `'static`). Returns the byte index immediately after the
/// closing `'` when matched.
fn scan_rust_char_literal(source: &str, i: usize) -> Option<usize> {
    let bytes = source.as_bytes();
    if bytes.get(i) != Some(&b'\'') {
        return None;
    }
    let after = i + 1;
    if after >= bytes.len() {
        return None;
    }
    if bytes[after] == b'\\' {
        let mut j = after + 1;
        while j < bytes.len() && j - after <= 12 && bytes[j] != b'\n' {
            if bytes[j] == b'\'' {
                return Some(j + 1);
            }
            j += 1;
        }
        return None;
    }
    let ch = source[after..].chars().next()?;
    if ch == '\'' || ch == '\n' || ch == '\r' {
        return None;
    }
    let close = after + ch.len_utf8();
    if bytes.get(close) == Some(&b'\'') {
        Some(close + 1)
    } else {
        None
    }
}

fn strip_comments_and_strings(source: &str, is_rust: bool) -> String {
    let bytes = source.as_bytes();
    let mut out = String::with_capacity(source.len());
    let mut i = 0;

    while i < bytes.len() {
        let b = bytes[i];
        // Line comment
        if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
            i += 2;
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        // Block comment (nested in Rust, flat in TS/JS)
        if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
            i += 2;
            let mut depth = 1usize;
            while i < bytes.len() && depth > 0 {
                if is_rust && i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'*' {
                    depth += 1;
                    i += 2;
                } else if i + 1 < bytes.len() && bytes[i] == b'*' && bytes[i + 1] == b'/' {
                    depth -= 1;
                    i += 2;
                } else {
                    if bytes[i] == b'\n' {
                        out.push('\n');
                    }
                    i += 1;
                }
            }
            out.push(' ');
            continue;
        }
        // Rust raw string: r"...", r#"..."#, br"...", br#"..."#
        if is_rust
            && (b == b'r' || (b == b'b' && bytes.get(i + 1) == Some(&b'r')))
            && (i == 0 || (!bytes[i - 1].is_ascii_alphanumeric() && bytes[i - 1] != b'_'))
        {
            let r_pos = if b == b'b' { i + 1 } else { i };
            let mut j = r_pos + 1;
            let mut hashes = 0usize;
            while j < bytes.len() && bytes[j] == b'#' {
                hashes += 1;
                j += 1;
            }
            if j < bytes.len() && bytes[j] == b'"' {
                i = j + 1;
                while i < bytes.len() {
                    if bytes[i] == b'\n' {
                        out.push('\n');
                    }
                    if bytes[i] == b'"'
                        && i + 1 + hashes <= bytes.len()
                        && bytes[i + 1..i + 1 + hashes].iter().all(|&h| h == b'#')
                    {
                        i += 1 + hashes;
                        break;
                    }
                    i += 1;
                }
                out.push(' ');
                continue;
            }
        }
        // Rust char literal (without swallowing Rust lifetimes like 'a)
        if is_rust && b == b'\'' {
            if let Some(next_i) = scan_rust_char_literal(source, i) {
                i = next_i;
                out.push(' ');
                continue;
            }
        }
        // Quoted strings ("..." in Rust/TS; '...' and `...` in TS)
        if b == b'"' || (!is_rust && (b == b'\'' || b == b'`')) {
            let quote = b;
            i += 1;
            while i < bytes.len() {
                if bytes[i] == b'\\' {
                    i += 1;
                    if i < bytes.len() {
                        if let Some(escaped) = source[i..].chars().next() {
                            if escaped == '\n' {
                                out.push('\n');
                            }
                            i += escaped.len_utf8();
                        } else {
                            break;
                        }
                    }
                    continue;
                }
                if bytes[i] == quote {
                    i += 1;
                    break;
                }
                if let Some(ch) = source[i..].chars().next() {
                    if ch == '\n' {
                        out.push('\n');
                    }
                    i += ch.len_utf8();
                } else {
                    break;
                }
            }
            out.push(' ');
            continue;
        }

        if let Some(ch) = source[i..].chars().next() {
            out.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }

    out
}

fn take_ident(s: &str) -> Option<&str> {
    let trimmed = s.trim_start();
    let mut chars = trimmed.char_indices();
    let (_, first) = chars.next()?;
    if !(first.is_ascii_alphabetic() || first == '_') {
        return None;
    }
    let mut end = first.len_utf8();
    for (idx, ch) in chars {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            end = idx + ch.len_utf8();
        } else {
            break;
        }
    }
    Some(&trimmed[..end])
}

fn strip_prefix_word<'a>(line: &'a str, prefix: &str) -> Option<&'a str> {
    let rest = line.strip_prefix(prefix)?;
    let first = rest.chars().next()?;
    if first.is_ascii_whitespace() {
        Some(rest.trim_start())
    } else {
        None
    }
}

fn extract_rust_symbol(trimmed: &str) -> Option<ExportedSymbol> {
    const PATTERNS: [(&str, &str); 10] = [
        ("pub async fn", "fn"),
        ("pub const fn", "fn"),
        ("pub unsafe fn", "fn"),
        ("pub fn", "fn"),
        ("pub struct", "struct"),
        ("pub enum", "enum"),
        ("pub trait", "trait"),
        ("pub type", "type"),
        ("pub const", "const"),
        ("pub static", "static"),
    ];

    for (prefix, kind) in PATTERNS {
        if let Some(rest) = strip_prefix_word(trimmed, prefix) {
            if let Some(name) = take_ident(rest) {
                return Some(ExportedSymbol {
                    kind: kind.to_string(),
                    name: name.to_string(),
                });
            }
        }
    }
    None
}

fn extract_ts_symbol(trimmed: &str) -> Option<ExportedSymbol> {
    const PATTERNS: [(&str, &str); 7] = [
        ("export async function", "function"),
        ("export function", "function"),
        ("export interface", "interface"),
        ("export type", "type"),
        ("export class", "class"),
        ("export const", "const"),
        ("export enum", "enum"),
    ];

    for (prefix, kind) in PATTERNS {
        if let Some(rest) = strip_prefix_word(trimmed, prefix) {
            if let Some(name) = take_ident(rest) {
                return Some(ExportedSymbol {
                    kind: kind.to_string(),
                    name: name.to_string(),
                });
            }
        }
    }
    None
}

pub fn extract_exported_symbols(path: &str, source: &str) -> Vec<ExportedSymbol> {
    let is_rust = path.ends_with(".rs");
    let is_ts = path.ends_with(".ts") || path.ends_with(".tsx");
    if !is_rust && !is_ts {
        return Vec::new();
    }

    let sanitized = strip_comments_and_strings(source, is_rust);
    let mut found = BTreeSet::new();

    for line in sanitized.lines() {
        let trimmed = line.trim_start();
        let sym = if is_rust {
            extract_rust_symbol(trimmed)
        } else {
            extract_ts_symbol(trimmed)
        };
        if let Some(symbol) = sym {
            found.insert(symbol);
        }
    }

    found.into_iter().collect()
}

pub fn check_symbol_fence(
    path: &str,
    before_source: &str,
    after_source: &str,
    fence: &SymbolFence,
) -> Vec<SymbolViolation> {
    let before = extract_exported_symbols(path, before_source);
    let after = extract_exported_symbols(path, after_source);

    let before_names: BTreeSet<&str> = before.iter().map(|s| s.name.as_str()).collect();
    let after_names: BTreeSet<&str> = after.iter().map(|s| s.name.as_str()).collect();

    let mut violations = Vec::new();

    let protected: BTreeSet<&str> = if fence.protected_symbols.is_empty() {
        before_names.clone()
    } else {
        fence.protected_symbols.iter().map(String::as_str).collect()
    };

    for symbol in protected {
        if !after_names.contains(symbol) {
            violations.push(SymbolViolation {
                path: path.to_string(),
                symbol: symbol.to_string(),
                kind: SymbolViolationKind::RemovedProtected,
                reason: format!("protected exported symbol '{symbol}' was removed from {path}"),
            });
        }
    }

    if let Some(allowed) = &fence.allowed_new_symbols {
        let allowed_set: BTreeSet<&str> = allowed.iter().map(String::as_str).collect();
        for symbol in &after_names {
            if !before_names.contains(symbol) && !allowed_set.contains(symbol) {
                violations.push(SymbolViolation {
                    path: path.to_string(),
                    symbol: (*symbol).to_string(),
                    kind: SymbolViolationKind::UnauthorizedAddition,
                    reason: format!(
                        "new exported symbol '{symbol}' in {path} is not in allowed_new_symbols"
                    ),
                });
            }
        }
    }

    violations
}
