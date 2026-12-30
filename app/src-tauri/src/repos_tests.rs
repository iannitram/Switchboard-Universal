use super::*;
use std::path::PathBuf;

fn temp_dir(tag: &str) -> PathBuf {
    let n = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let d = std::env::temp_dir().join(format!("sb-rc-{tag}-{}-{n}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}
fn s(xs: &[&str]) -> Vec<String> {
    xs.iter().map(|x| (*x).to_string()).collect()
}

#[test]
fn repos_view_empty_then_after_save() {
    let d = temp_dir("vs");
    let e = repos_view(&d).unwrap();
    assert!(e.order.is_empty() && e.updated_at.is_none() && e.note.is_none());
    let sv = save_repos(&d, &s(&["a/one"]), 1_700_000_000).unwrap();
    assert_eq!(
        (sv.order, sv.updated_at, sv.note),
        (s(&["a/one"]), Some(1_700_000_000), None)
    );
    assert!(d.join("priority.json").exists());
    let bk = repos_view(&d).unwrap();
    assert_eq!(
        (bk.order, bk.updated_at, bk.note),
        (s(&["a/one"]), Some(1_700_000_000), None)
    );
    std::fs::remove_dir_all(&d).unwrap();
}

#[test]
fn save_repos_refuses_bad_entry_and_writes_nothing() {
    let d = temp_dir("ref");
    assert!(
        matches!(save_repos(&d, &s(&["a"]), 1_700_000_000), Err(CoreError::Refused(m)) if m.contains("not owner/name"))
    );
    assert!(!d.join("priority.json").exists());
    std::fs::remove_dir_all(&d).unwrap();
}

#[test]
fn save_repos_sets_note_when_repo_is_taken_off() {
    let d = temp_dir("note");
    assert_eq!(
        save_repos(&d, &s(&["a/one", "b/two"]), 1_700_000_000)
            .unwrap()
            .note,
        None
    );
    let second = save_repos(&d, &s(&["a/one"]), 1_700_000_060).unwrap();
    assert_eq!(second.note.as_deref(), Some("Taken off the list: b/two. A repo off the list is no longer read, shown or backed up weekly; its stored data and its backups stay on disk."));
    assert_eq!(repos_view(&d).unwrap().note, None);
    std::fs::remove_dir_all(&d).unwrap();
}
