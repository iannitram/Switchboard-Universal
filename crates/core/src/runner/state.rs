//! The run state of one unit in one workflow: where it is, how often each step failed, and what
//! the last call did. It is saved after every call, so a restart resumes at the same step. Each
//! file is read and written whole through the state-file module (`state_file`); the store takes
//! no lock.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::CoreError;

/// What `on_fail` decided once a step's retries were used up. The run stops here until a person
/// or the named step takes it on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "via", rename_all = "snake_case")]
pub enum Halt {
    /// Hand the unit to another step; holds the spec's `escalate_via` text.
    Escalate(String),
    Park,
    AskOwner,
    Fail,
}

/// What the last call did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Last {
    /// Moved to `to_state_ok`.
    Done,
    /// Exit 75: nothing changed.
    NotNow,
    /// A failure with retries left; the next call runs the same step again.
    Retry,
    /// A failure that halted the run.
    Halted,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunState {
    pub spec: String,
    pub unit: String,
    pub state: String,
    /// Failures so far per step id; a step that succeeds starts again from zero.
    pub failures: BTreeMap<String, u64>,
    /// The step the next call must run again after a failure that may be retried.
    pub retry_step: Option<String>,
    pub halt: Option<Halt>,
    pub last_step: Option<String>,
    pub last: Option<Last>,
    /// Why the last call ended as it did ("not now", the failed check, the exit code).
    pub note: String,
}

impl RunState {
    pub fn new(spec: &str, unit: &str, state: &str) -> Self {
        Self {
            spec: spec.to_string(),
            unit: unit.to_string(),
            state: state.to_string(),
            failures: BTreeMap::new(),
            retry_step: None,
            halt: None,
            last_step: None,
            last: None,
            note: String::new(),
        }
    }
}

/// Run states kept as one JSON file per spec and unit under one folder.
#[derive(Debug, Clone)]
pub struct StateStore {
    dir: PathBuf,
}

/// What `state_file::load` reads for this store. No file is `Saved(None)`: the unit has not
/// started. A file must hold a whole `RunState`; one holding only `null` is a parse error.
#[derive(Default)]
struct Saved(Option<RunState>);

impl<'de> Deserialize<'de> for Saved {
    fn deserialize<D: serde::Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        RunState::deserialize(from).map(|state| Saved(Some(state)))
    }
}

impl StateStore {
    pub fn new(dir: &Path) -> Self {
        Self {
            dir: dir.to_path_buf(),
        }
    }

    fn file(&self, spec: &str, unit: &str) -> PathBuf {
        let safe = |text: &str| -> String {
            text.chars()
                .map(|c| {
                    if c.is_alphanumeric() || c == '-' {
                        c
                    } else {
                        '_'
                    }
                })
                .collect()
        };
        self.dir
            .join(format!("{}--{}.json", safe(spec), safe(unit)))
    }

    /// The saved state, or `None` when this unit has not started. A file that does not parse is an
    /// error: a run is never restarted from a guess.
    pub fn load(&self, spec: &str, unit: &str) -> Result<Option<RunState>, CoreError> {
        crate::state_file::load::<Saved>(&self.file(spec, unit)).map(|saved| saved.0)
    }

    pub fn save(&self, state: &RunState) -> Result<(), CoreError> {
        crate::state_file::save(&self.file(&state.spec, &state.unit), state)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_missing_file_is_no_state() {
        let dir = std::env::temp_dir().join(format!("sb-542-{}", crate::lock::run_tag()));
        let store = StateStore::new(&dir);
        assert_eq!(store.load("s", "u").unwrap(), None);

        let state = RunState::new("s", "u", "start");
        store.save(&state).unwrap();
        assert_eq!(store.load("s", "u").unwrap(), Some(state));
        let file = dir.join("s--u.json");
        assert!(std::fs::read_to_string(&file).unwrap().ends_with("}\n"));

        std::fs::write(&file, "{ nope").unwrap();
        assert!(matches!(store.load("s", "u"), Err(CoreError::Parse(_))));
        std::fs::write(&file, "null").unwrap();
        match store.load("s", "u") {
            Err(CoreError::Parse(text)) => {
                assert!(text.contains(&file.display().to_string()), "{text}")
            }
            other => panic!("not a parse error: {other:?}"),
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
