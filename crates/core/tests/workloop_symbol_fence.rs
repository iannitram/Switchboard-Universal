use switchboard_core::workloop::symbols::{
    check_symbol_fence, extract_exported_symbols, ExportedSymbol, SymbolFence, SymbolViolationKind,
};

#[test]
fn extracts_rust_exports_and_ignores_comments_strings_and_private() {
    let source = r#"
// pub fn fake_comment() {}
/* pub struct FakeBlock; */
pub fn real_fn() -> &'static str { "pub fn fake_string() {}" }
pub async fn async_fn() {}
pub const fn const_fn() -> usize { 1 }
pub struct RealStruct;
pub enum RealEnum { A }
pub trait RealTrait {}
pub type RealType = u64;
pub const REAL_CONST: usize = 3;
pub static REAL_STATIC: usize = 4;
pub(crate) fn crate_only() {}
fn private_helper() {}
"#;

    let syms = extract_exported_symbols("crates/core/src/lib.rs", source);
    let expected = vec![
        ExportedSymbol {
            kind: "const".to_string(),
            name: "REAL_CONST".to_string(),
        },
        ExportedSymbol {
            kind: "enum".to_string(),
            name: "RealEnum".to_string(),
        },
        ExportedSymbol {
            kind: "fn".to_string(),
            name: "async_fn".to_string(),
        },
        ExportedSymbol {
            kind: "fn".to_string(),
            name: "const_fn".to_string(),
        },
        ExportedSymbol {
            kind: "fn".to_string(),
            name: "real_fn".to_string(),
        },
        ExportedSymbol {
            kind: "static".to_string(),
            name: "REAL_STATIC".to_string(),
        },
        ExportedSymbol {
            kind: "struct".to_string(),
            name: "RealStruct".to_string(),
        },
        ExportedSymbol {
            kind: "trait".to_string(),
            name: "RealTrait".to_string(),
        },
        ExportedSymbol {
            kind: "type".to_string(),
            name: "RealType".to_string(),
        },
    ];
    assert_eq!(syms, expected);
}

#[test]
fn extracts_typescript_exports_and_ignores_comments_and_strings() {
    let source = r#"
// export function fakeLine() {}
/* export class FakeBlock {} */
export function runTask() { return "export const fakeStr = 1"; }
export async function fetchData() {}
export interface TaskSpec { id: string; }
export type TaskId = string;
export class Worker {}
export const VERSION = 1;
export enum Mode { Fast }
function internalHelper() {}
"#;

    let syms = extract_exported_symbols("web/src/tasks.ts", source);
    let names: Vec<&str> = syms.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(
        names,
        vec![
            "Worker",
            "VERSION",
            "Mode",
            "fetchData",
            "runTask",
            "TaskSpec",
            "TaskId"
        ]
    );
}

#[test]
fn detects_removed_protected_and_unauthorized_additions() {
    let before = "pub fn keep_me() {}\npub struct CoreData;\n";
    let after = "pub struct CoreData;\npub fn sneak_export() {}\nfn private_ok() {}\n";

    let fence = SymbolFence {
        protected_symbols: vec!["keep_me".to_string(), "CoreData".to_string()],
        allowed_new_symbols: Some(vec![]),
    };

    let violations = check_symbol_fence("src/lib.rs", before, after, &fence);
    assert_eq!(violations.len(), 2);
    assert!(violations
        .iter()
        .any(|v| v.symbol == "keep_me" && v.kind == SymbolViolationKind::RemovedProtected));
    assert!(
        violations
            .iter()
            .any(|v| v.symbol == "sneak_export"
                && v.kind == SymbolViolationKind::UnauthorizedAddition)
    );
}

#[test]
fn empty_protected_list_protects_all_before_exports() {
    let before = "export function alpha() {}\nexport interface Beta {}\n";
    let after = "export function alpha() {}\nexport function gamma() {}\n";

    let fence = SymbolFence {
        protected_symbols: Vec::new(),
        allowed_new_symbols: None,
    };

    let violations = check_symbol_fence("src/api.tsx", before, after, &fence);
    assert_eq!(violations.len(), 1);
    assert_eq!(violations[0].symbol, "Beta");
    assert_eq!(violations[0].kind, SymbolViolationKind::RemovedProtected);
}

#[test]
fn handles_raw_strings_char_literals_lifetimes_nested_comments_and_utf8_escapes() {
    let rust_src = "/* outer /* pub fn nested_fake() {} */ still comment */\n\
        const Q: char = '\"';\n\
        const RAW: &str = r#\"\npub fn raw_fake() {}\n\"#;\n\
        const UTF: &str = \"\\α\npub fn utf_fake() {}\";\n\
        pub fn borrow<'a>(s: &'a str) -> &'a str { s }\n";
    let rust_syms = extract_exported_symbols("src/lib.rs", rust_src);
    assert_eq!(
        rust_syms,
        vec![ExportedSymbol {
            kind: "fn".to_string(),
            name: "borrow".to_string(),
        }]
    );

    let ts_src = "const a = 'export function singleFake() {}';\n\
        const b = `multi\nexport const templateFake = 1;\n`;\n\
        export const REAL_TS = 42;\n";
    let ts_syms = extract_exported_symbols("src/mod.ts", ts_src);
    assert_eq!(
        ts_syms,
        vec![ExportedSymbol {
            kind: "const".to_string(),
            name: "REAL_TS".to_string(),
        }]
    );
}
