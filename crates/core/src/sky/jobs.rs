//! SKY-4, SKY-8: the fleet jobs in flight, read from the fleet ledger's events, so the sky, the
//! constellation and the star card name the same job (#343).

use std::collections::BTreeMap;

use serde_json::Value;

use crate::sky::model::StarJob;

/// The jobs in flight in `events` (the ledger, oldest first): for each `<repo>#<n>` id, the last
/// `start` with no `end` after it from the same machine (an event that names no machine matches
/// any). A bare name that fits two or more repos is marked on neither (`ambiguous_ids`). The job
/// reads `<lane> <model> on <machine>, attempt <n>`, each part only when the event has it.
pub fn in_flight(events: &[Value], repos: &[String]) -> Vec<StarJob> {
    let mut running: BTreeMap<(String, u64), Option<&Value>> = BTreeMap::new();
    for event in events {
        let Some(key) = field(event, "id").and_then(|id| star_of(&id, repos)) else {
            continue;
        };
        apply_event(&mut running, key, event);
    }
    running
        .into_iter()
        .filter_map(|((repo, number), start)| {
            Some(StarJob {
                repo,
                number,
                job: job_text(start?),
            })
        })
        .collect()
}

/// Raw ledger ids (e.g. `good#2`) in flight by `in_flight`'s rule whose bare repo matches >= 2 repos.
pub fn ambiguous_ids(events: &[Value], repos: &[String]) -> Vec<String> {
    let mut running: BTreeMap<String, Option<&Value>> = BTreeMap::new();
    for event in events {
        let Some(id) = field(event, "id") else {
            continue;
        };
        if !is_ambiguous(&id, repos) {
            continue;
        }
        apply_event(&mut running, id, event);
    }
    running
        .into_iter()
        .filter_map(|(id, start)| start.map(|_| id))
        .collect()
}

fn apply_event<'a, K: Ord>(running: &mut BTreeMap<K, Option<&'a Value>>, key: K, event: &'a Value) {
    match event.get("event").and_then(Value::as_str) {
        Some("start") => {
            running.insert(key, Some(event));
        }
        Some("end") => {
            if let Some(slot) = running.get_mut(&key) {
                let same_machine = slot.is_some_and(|start| {
                    field(start, "machine").is_none()
                        || field(event, "machine").is_none()
                        || field(start, "machine") == field(event, "machine")
                });
                if same_machine {
                    *slot = None;
                }
            }
        }
        _ => {}
    }
}

fn is_ambiguous(id: &str, repos: &[String]) -> bool {
    let Some((repo, n)) = id.rsplit_once('#') else {
        return false;
    };
    if repo.is_empty() || repo.contains('/') || n.parse::<u64>().is_err() {
        return false;
    }
    let suffix = format!("/{repo}");
    repos
        .iter()
        .filter(|r| r.ends_with(suffix.as_str()))
        .count()
        >= 2
}

/// `<repo>#<n>` as (`owner/name`, n); `None` if invalid or bare name matches >= 2 repos.
fn star_of(id: &str, repos: &[String]) -> Option<(String, u64)> {
    let (repo, n) = id.rsplit_once('#')?;
    let number = n.parse::<u64>().ok()?;
    if repo.is_empty() {
        return None;
    }
    let full = if repo.contains('/') {
        repo.to_string()
    } else {
        let suffix = format!("/{repo}");
        let mut matches = repos.iter().filter(|r| r.ends_with(suffix.as_str()));
        match (matches.next(), matches.next()) {
            (Some(_), Some(_)) => return None,
            (Some(first), None) => first.clone(),
            (None, _) => repo.to_string(),
        }
    };
    Some((full, number))
}

/// A string or number field as text.
fn field(event: &Value, key: &str) -> Option<String> {
    match event.get(key)? {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

/// `<lane> <model> on <machine>, attempt <n>`; `a job` when it names neither lane nor model.
fn job_text(start: &Value) -> String {
    let mut text = [field(start, "lane"), field(start, "model")]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" ");
    if text.is_empty() {
        text = "a job".to_string();
    }
    if let Some(machine) = field(start, "machine") {
        text.push_str(&format!(" on {machine}"));
    }
    if let Some(attempt) = field(start, "attempt") {
        text.push_str(&format!(", attempt {attempt}"));
    }
    text
}
