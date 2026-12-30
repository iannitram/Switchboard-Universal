//! AUTO-7: a job's prompt starts with the target repo's `AGENTS.md`, read from this machine's
//! clone of the repo when the job is written; without one the prompt is the brief alone.

use serde_json::Value;
use std::path::PathBuf;
use switchboard_core::autopilot::passes::{review_fleet_job, with_repo_rules, write_job};
use switchboard_core::autopilot::review::Rung;

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("sb-auto7-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn the_repos_agents_file_goes_at_the_top_of_the_prompt() {
    let clone = temp_dir("rules");
    std::fs::write(clone.join("AGENTS.md"), "Rule one.\n\n").unwrap();
    assert_eq!(
        with_repo_rules(&clone, "o/demo", "Do it.\n"),
        "The rules of o/demo, from its AGENTS.md:\n\nRule one.\n\nYour task:\n\nDo it.\n"
    );
}

#[test]
fn nothing_is_added_without_a_file_a_clone_or_any_words() {
    let clone = temp_dir("none");
    assert_eq!(with_repo_rules(&clone, "o/demo", "Do it.\n"), "Do it.\n");
    assert_eq!(
        with_repo_rules(&clone.join("gone"), "o/demo", "Do it.\n"),
        "Do it.\n"
    );
    std::fs::write(clone.join("AGENTS.md"), "  \n\n  \n").unwrap();
    assert_eq!(with_repo_rules(&clone, "o/demo", "Do it.\n"), "Do it.\n");
}

#[test]
fn an_agents_file_that_is_not_utf8_adds_nothing() {
    let clone = temp_dir("bytes");
    std::fs::write(clone.join("AGENTS.md"), [0xffu8, 0xfe]).unwrap();
    assert_eq!(with_repo_rules(&clone, "o/demo", "Do it.\n"), "Do it.\n");
}

/// Writes a review job over `dir`'s `dev` root; answers the prompt and the job file.
fn written(dir: &std::path::Path, brief: &str) -> (String, Value, PathBuf) {
    let jobs = dir.join("jobs");
    let job = review_fleet_job("iannitram/demo", 7, 12, Rung::Easy, "qwen", "chatgpt");
    let path = write_job(&jobs, &dir.join("dev"), &job, brief).unwrap();
    let file: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let prompt_path = jobs.join(format!("{}.md", job["id"].as_str().unwrap()));
    let prompt = std::fs::read_to_string(&prompt_path).unwrap();
    (prompt, file, prompt_path)
}

#[test]
fn a_written_job_starts_with_the_clones_rules() {
    let dir = temp_dir("job");
    let clone = dir.join("dev").join("demo");
    std::fs::create_dir_all(&clone).unwrap();
    std::fs::write(clone.join("AGENTS.md"), "Rule one.\n").unwrap();
    let (prompt, job, prompt_path) = written(&dir, "the brief\n");
    assert!(prompt.starts_with("The rules of iannitram/demo, from its AGENTS.md:"));
    assert!(prompt.ends_with("the brief\n"));
    assert_eq!(job["prompt_file"], prompt_path.to_str().unwrap());
    assert_eq!(job["clone"], clone.to_str().unwrap());
}

#[test]
fn a_written_job_without_a_clone_has_the_brief_alone() {
    let dir = temp_dir("job-no-clone");
    assert_eq!(written(&dir, "the brief\n").0, "the brief\n");
}
