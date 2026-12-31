//! The step engine: runs one step of a loaded spec for one unit and moves its saved run state.
//!
//! Exit 75 is not now: the state is unchanged and the note says "not now". Exit 0 with every
//! done_when check holding moves to `to_state_ok`. Any other result moves to `to_state_fail` and
//! counts a failure: while the count is within `on_fail.retry` the next call runs the same step
//! again, then `on_fail.then` halts the run (`escalate`, `park`, `ask-owner`, else fail).
//!
//! A step whose home is the pipeline and that has a command goes through the fleet bridge, whatever
//! its kind. Every other step goes to the `StepRunner` the caller gives; the engine starts no
//! process of its own. In `Engine::step_with_context`, placeholder tokens such as `<repo>`,
//! `<issue>` or `<batch_file>` in a command are substituted from `StepContext` (seeded with `unit`,
//! plus `repo` and `issue` for `owner/name#123` units), failing closed with `CoreError::Parse` on
//! unresolved placeholders before invoking `fleet.py` or saving modified state; `Engine::step`
//! keeps raw uninterpolated arguments for legacy callers. After a retryable
//! failure the saved state is already `to_state_fail`, but the pending retry pins the failed step,
//! so any step that leaves `to_state_fail` waits until the retries are used up.

use std::collections::BTreeMap;

use serde_json::Value;

use super::spec::{Check, Spec, Step};
use super::state::{Halt, Last, RunState, StateStore};
use crate::fleet::FleetBridge;
use crate::CoreError;

/// Named values substituted for `<placeholder>` tokens in a step's command.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StepContext {
    pub vars: BTreeMap<String, String>,
}

impl StepContext {
    pub fn new() -> Self {
        Self::default()
    }

    /// Seed `unit`, and `repo` + `issue` when `unit` has `owner/name#123` shape.
    pub fn from_unit(unit: &str) -> Self {
        let mut ctx = Self::new();
        if !unit.is_empty() {
            ctx.insert("unit", unit);
        }
        if let Some((repo, num)) = unit.split_once('#') {
            if !repo.is_empty() && !num.is_empty() && num.bytes().all(|b| b.is_ascii_digit()) {
                ctx.insert("repo", repo);
                ctx.insert("issue", num);
            }
        }
        ctx
    }

    pub fn with(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.insert(key, value);
        self
    }

    pub fn insert(&mut self, key: impl Into<String>, value: impl Into<String>) {
        self.vars.insert(key.into(), value.into());
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.vars.get(key).map(String::as_str)
    }

    fn merged_for_unit(&self, unit: &str) -> Self {
        let mut merged = Self::from_unit(unit);
        for (k, v) in &self.vars {
            merged.vars.insert(k.clone(), v.clone());
        }
        merged
    }
}

fn is_placeholder_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.')
}

/// Substitute `<token>` placeholders in `command` from `ctx`, failing closed with
/// `CoreError::Parse` if any `<token>` is missing or empty in `ctx`.
pub fn interpolate_command(command: &str, ctx: &StepContext) -> Result<String, CoreError> {
    let bytes = command.as_bytes();
    let mut out = String::with_capacity(command.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'<' {
            let start = i + 1;
            let mut end = start;
            while end < bytes.len() && is_placeholder_byte(bytes[end]) {
                end += 1;
            }
            if end > start && end < bytes.len() && bytes[end] == b'>' {
                let key = &command[start..end];
                let val = ctx.get(key).filter(|v| !v.is_empty()).ok_or_else(|| {
                    CoreError::Parse(format!(
                        "unresolved placeholder `<{key}>` in command `{command}`"
                    ))
                })?;
                out.push_str(val);
                i = end + 1;
                continue;
            }
        }
        let ch = command[i..]
            .chars()
            .next()
            .ok_or_else(|| CoreError::Parse("invalid UTF-8 boundary".into()))?;
        out.push(ch);
        i += ch.len_utf8();
    }
    Ok(out)
}

/// Substitute `<token>` placeholders word-by-word so replacement values containing spaces remain
/// one argument element.
pub fn interpolate_words(words: &[&str], ctx: &StepContext) -> Result<Vec<String>, CoreError> {
    words.iter().map(|w| interpolate_command(w, ctx)).collect()
}

/// What a step's command or task produced.
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    /// It finished with this exit code; `json` is its stdout when that parsed as JSON.
    Exit { code: i32, json: Option<Value> },
    /// Exit 75: not now.
    NotNow,
}

/// Starts the command, model task or question of a step for one unit.
pub trait StepRunner {
    fn run(&self, step: &Step, unit: &str) -> Result<Outcome, CoreError>;

    fn run_with_context(
        &self,
        step: &Step,
        unit: &str,
        _ctx: &StepContext,
    ) -> Result<Outcome, CoreError> {
        self.run(step, unit)
    }
}

/// Decides whether one done_when check holds for an outcome.
pub trait Checker {
    fn holds(&self, check: &Check, outcome: &Outcome) -> bool;
}

/// Understands exactly `exit 0`, `exit 0 with JSON on stdout` and `exit 0 and JSON .path == <json
/// literal>`. Fails closed: a check text the grammar does not consume entirely (prose after
/// `exit 0`, a `:` or `;` tail, another JSON phrasing) is unmet, never guessed to hold.
pub struct BasicChecks;

impl Checker for BasicChecks {
    fn holds(&self, check: &Check, outcome: &Outcome) -> bool {
        let Outcome::Exit { code: 0, json } = outcome else {
            return false;
        };
        let Some(rest) = check.check.trim().strip_prefix("exit 0") else {
            return false;
        };
        if rest.is_empty() {
            return true;
        }
        if rest == " with JSON on stdout" {
            return json.is_some();
        }
        let Some(rest) = rest.strip_prefix(" and JSON .") else {
            return false;
        };
        let Some((path, literal)) = rest.split_once(" == ") else {
            return false;
        };
        let Ok(want) = serde_json::from_str::<Value>(literal) else {
            return false;
        };
        if path.is_empty() || path.contains(char::is_whitespace) {
            return false;
        }
        let Some(mut value) = json.as_ref() else {
            return false;
        };
        for key in path.split('.') {
            match value.get(key) {
                Some(next) => value = next,
                None => return false,
            }
        }
        *value == want
    }
}

/// What one call did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StepReport {
    /// No step starts from the current state, or the run is halted.
    Idle,
    /// Exit 75: the state is unchanged.
    NotNow,
    /// Moved to `to_state_ok`.
    Done { step: String, state: String },
    /// A check or the exit failed and the run moved to `to_state_fail`; retries are left.
    Retry {
        step: String,
        state: String,
        attempt: u64,
    },
    /// A failure with no retries left: moved to `to_state_fail` and halted.
    Halted {
        step: String,
        state: String,
        halt: Halt,
    },
}

pub struct Engine<'a> {
    pub bridge: &'a FleetBridge,
    pub runner: &'a dyn StepRunner,
    pub checks: &'a dyn Checker,
    pub store: &'a StateStore,
}

impl Engine<'_> {
    /// Run the next step of `spec` for `unit` without placeholder substitution (backwards
    /// compatible with pre-context callers) and save the run state.
    pub fn step(&self, spec: &Spec, unit: &str) -> Result<StepReport, CoreError> {
        self.step_inner(spec, unit, None)
    }

    /// Run the next step of `spec` for `unit` with `StepContext` overrides merged over
    /// `StepContext::from_unit(unit)`, substituting `<placeholder>` tokens and saving the run
    /// state on completion.
    pub fn step_with_context(
        &self,
        spec: &Spec,
        unit: &str,
        ctx: &StepContext,
    ) -> Result<StepReport, CoreError> {
        self.step_inner(spec, unit, Some(ctx))
    }

    fn step_inner(
        &self,
        spec: &Spec,
        unit: &str,
        ctx: Option<&StepContext>,
    ) -> Result<StepReport, CoreError> {
        let mut run = match self.store.load(&spec.id, unit)? {
            Some(run) => run,
            None => {
                let first = spec
                    .states
                    .first()
                    .ok_or_else(|| CoreError::Parse(format!("spec {}: no states", spec.id)))?;
                RunState::new(&spec.id, unit, &first.id)
            }
        };
        if run.halt.is_some() {
            return Ok(StepReport::Idle);
        }
        let step = match &run.retry_step {
            Some(id) => spec.steps.iter().find(|s| &s.id == id),
            None => spec.steps.iter().find(|s| s.from_state == run.state),
        };
        let Some(step) = step else {
            return Ok(StepReport::Idle);
        };
        let merged = ctx.map(|c| c.merged_for_unit(unit));
        run.last_step = Some(step.id.clone());
        let outcome = self.start(step, unit, merged.as_ref())?;
        if outcome == Outcome::NotNow {
            run.last = Some(Last::NotNow);
            run.note = "not now".into();
            self.store.save(&run)?;
            return Ok(StepReport::NotNow);
        }
        let unmet = step
            .done_when
            .iter()
            .find(|check| !self.checks.holds(check, &outcome));
        let report = match (&outcome, unmet) {
            (Outcome::Exit { code: 0, .. }, None) => {
                run.state = step.to_state_ok.clone();
                run.failures.remove(&step.id);
                run.retry_step = None;
                run.last = Some(Last::Done);
                run.note.clear();
                StepReport::Done {
                    step: step.id.clone(),
                    state: run.state.clone(),
                }
            }
            _ => {
                run.note = match (&outcome, unmet) {
                    (Outcome::Exit { code, .. }, _) if *code != 0 => format!("exit {code}"),
                    (_, Some(check)) => format!("check failed: {}", check.check),
                    _ => "failed".into(),
                };
                run.state = step.to_state_fail.clone();
                let attempt = run.failures.entry(step.id.clone()).or_insert(0);
                *attempt += 1;
                let attempt = *attempt;
                if attempt <= step.on_fail.retry {
                    run.retry_step = Some(step.id.clone());
                    run.last = Some(Last::Retry);
                    StepReport::Retry {
                        step: step.id.clone(),
                        state: run.state.clone(),
                        attempt,
                    }
                } else {
                    let halt = match step.on_fail.then.as_str() {
                        "escalate" => Halt::Escalate(step.on_fail.escalate_via.clone()),
                        "park" => Halt::Park,
                        "ask-owner" => Halt::AskOwner,
                        _ => Halt::Fail,
                    };
                    run.retry_step = None;
                    run.halt = Some(halt.clone());
                    run.last = Some(Last::Halted);
                    StepReport::Halted {
                        step: step.id.clone(),
                        state: run.state.clone(),
                        halt,
                    }
                }
            }
        };
        self.store.save(&run)?;
        Ok(report)
    }

    /// Start the step: a step with home `pipeline` and a command, of any kind, runs through the
    /// fleet bridge (interpolating `<placeholder>` tokens when `ctx` is supplied); anything else
    /// goes through `runner`.
    fn start(
        &self,
        step: &Step,
        unit: &str,
        ctx: Option<&StepContext>,
    ) -> Result<Outcome, CoreError> {
        if step.run.home != "pipeline" || step.run.command.trim().is_empty() {
            return match ctx {
                Some(c) => self.runner.run_with_context(step, unit, c),
                None => self.runner.run(step, unit),
            };
        }
        let raw_words: Vec<&str> = step
            .run
            .command
            .split_whitespace()
            .skip_while(|w| !w.ends_with("fleet.py"))
            .skip(1)
            .filter(|w| *w != "--json")
            .collect();
        if raw_words.is_empty() {
            return Err(CoreError::Parse(format!(
                "step {}: a pipeline command must run fleet.py",
                step.id
            )));
        }
        let filled: Vec<String>;
        let word_refs: Vec<&str> = match ctx {
            Some(c) => {
                filled = interpolate_words(&raw_words, c)?;
                filled.iter().map(String::as_str).collect()
            }
            None => raw_words,
        };
        Ok(match self.bridge.run_outcome(&word_refs) {
            Ok((Some(75), _)) => Outcome::NotNow,
            Ok((Some(code), json)) => Outcome::Exit { code, json },
            Ok((None, _)) => {
                return Err(CoreError::Parse(format!(
                    "step {}: pipeline process exited without a code",
                    step.id
                )))
            }
            Err(e) => return Err(CoreError::Fleet(e)),
        })
    }
}
