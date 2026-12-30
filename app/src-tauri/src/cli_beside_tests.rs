use super::*;
use std::path::PathBuf;

fn temp_dir(tag: &str) -> PathBuf {
    let n = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let d = std::env::temp_dir().join(format!("sb-cb-{tag}-{}-{n}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn cli_name() -> &'static str {
    if cfg!(windows) {
        "switchboard.exe"
    } else {
        "switchboard"
    }
}

#[test]
fn empty_args_returns_none() {
    let d = temp_dir("empty");
    std::fs::write(d.join(cli_name()), "").unwrap();
    assert_eq!(cli_beside(&d.join("app"), &[]), None);
    std::fs::remove_dir_all(&d).unwrap();
}

#[test]
fn existing_sibling_cli_returns_path_and_args() {
    let d = temp_dir("present");
    let cli = d.join(cli_name());
    std::fs::write(&cli, "").unwrap();
    let args = vec!["sky".to_string(), "--json".to_string()];
    assert_eq!(cli_beside(&d.join("app"), &args), Some((cli, args)));
    std::fs::remove_dir_all(&d).unwrap();
}

#[test]
fn missing_sibling_cli_returns_none() {
    let d = temp_dir("missing");
    assert_eq!(cli_beside(&d.join("app"), &["sky".to_string()]), None);
    std::fs::remove_dir_all(&d).unwrap();
}
