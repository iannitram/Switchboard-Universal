//! Multi-machine loadout registry, 3-minute silence eviction, and routing selection.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::abilities::canon_machine;
use crate::clock::UnixSeconds;
use crate::it::{unmet, Loadout};
use crate::state_file;
use crate::unit::lease::TreeEdit;
use crate::CoreError;

/// Expected cadence for publishing machine loadouts to `fleet-state`.
pub const PUBLISH_INTERVAL_SECONDS: i64 = 60;

/// Machines silent longer than this threshold drop out of routing.
pub const SILENCE_DROP_SECONDS: i64 = 180;

/// Maximum tolerated forward clock skew before a snapshot is treated as untrusted.
pub const MAX_FUTURE_SKEW_SECONDS: i64 = 60;

/// Lock wait timeout when updating `<data_dir>/loadouts/fleet.json`.
pub const LOADOUT_LOCK_WAIT: Duration = Duration::from_secs(10);

/// Characters disallowed in canonical machine identifiers used as filenames.
const FORBIDDEN_MACHINE_CHARS: &[char] = &['/', '\\', ':', '*', '?', '"', '<', '>', '|'];

fn validate_machine_id(machine: &str) -> Result<(), CoreError> {
    if machine.is_empty() {
        return Err(CoreError::Refused(
            "machine id must not be empty".to_owned(),
        ));
    }
    if machine.contains("..") {
        return Err(CoreError::Refused(format!(
            "machine id '{machine}' must not contain '..'"
        )));
    }
    if machine.chars().any(char::is_control) {
        return Err(CoreError::Refused(format!(
            "machine id '{machine}' must not contain control characters"
        )));
    }
    if machine
        .chars()
        .any(|ch| FORBIDDEN_MACHINE_CHARS.contains(&ch))
    {
        return Err(CoreError::Refused(format!(
            "machine id '{machine}' contains a forbidden path character"
        )));
    }
    Ok(())
}

/// Snapshot of a single machine's loadout published to `fleet-state`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MachineLoadout {
    /// Canonical machine identifier.
    pub machine: String,
    /// Publication timestamp in Unix seconds.
    pub published_at: UnixSeconds,
    /// Machine capability and busyness snapshot.
    pub loadout: Loadout,
}

impl MachineLoadout {
    /// Build a validated `MachineLoadout` with a canonicalized machine identifier.
    pub fn new(
        machine: &str,
        published_at: UnixSeconds,
        loadout: Loadout,
    ) -> Result<Self, CoreError> {
        let trimmed = machine.trim();
        validate_machine_id(trimmed)?;
        let canonical = canon_machine(trimmed);
        validate_machine_id(&canonical)?;
        Ok(Self {
            machine: canonical,
            published_at,
            loadout,
        })
    }

    /// Return `true` when the machine has been silent strictly longer than 3 minutes.
    pub fn is_silent(&self, now: UnixSeconds) -> bool {
        if self.published_at > now.saturating_add(MAX_FUTURE_SKEW_SECONDS) {
            return true;
        }
        now.saturating_sub(self.published_at) > SILENCE_DROP_SECONDS
    }

    /// Return `true` when at least one publish interval (60 seconds) has elapsed
    /// or the stored timestamp is outside the forward skew window.
    pub fn publish_due(&self, now: UnixSeconds) -> bool {
        if self.published_at > now.saturating_add(MAX_FUTURE_SKEW_SECONDS) {
            return true;
        }
        now.saturating_sub(self.published_at) >= PUBLISH_INTERVAL_SECONDS
    }

    /// Encode this record as a `fleet-state` upsert at `loadouts/<machine>.json`.
    pub fn to_tree_edit(&self) -> Result<TreeEdit, CoreError> {
        let canonical = canon_machine(self.machine.trim());
        validate_machine_id(&canonical)?;
        let normalized = Self {
            machine: canonical.clone(),
            published_at: self.published_at,
            loadout: self.loadout.clone(),
        };
        let content = serde_json::to_vec_pretty(&normalized).map_err(|err| {
            CoreError::Parse(format!("failed to serialize MachineLoadout: {err}"))
        })?;
        Ok(TreeEdit::Upsert {
            path: format!("loadouts/{canonical}.json"),
            content,
        })
    }

    /// Decode and validate a `MachineLoadout` from JSON bytes.
    pub fn from_json_bytes(bytes: &[u8]) -> Result<Self, CoreError> {
        let parsed: Self = serde_json::from_slice(bytes)
            .map_err(|err| CoreError::Parse(format!("failed to parse MachineLoadout: {err}")))?;
        Self::new(&parsed.machine, parsed.published_at, parsed.loadout)
    }
}

/// Persisted fleet loadout map keyed by canonical machine identifier.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FleetLoadoutTable {
    /// Latest known loadout record per canonical machine ID.
    pub machines: BTreeMap<String, MachineLoadout>,
}

/// File-backed registry storing fleet loadouts at `<data_dir>/loadouts/fleet.json`.
pub struct LoadoutRegistry {
    path: PathBuf,
}

impl LoadoutRegistry {
    /// Open a registry backed by `<data_dir>/loadouts/fleet.json`.
    pub fn new(data_dir: &Path) -> Self {
        Self {
            path: data_dir.join("loadouts").join("fleet.json"),
        }
    }

    /// Insert or update a machine loadout unless an existing record is newer.
    pub fn upsert(&self, record: MachineLoadout) -> Result<(), CoreError> {
        let normalized = MachineLoadout::new(&record.machine, record.published_at, record.loadout)?;
        state_file::change(
            &self.path,
            LOADOUT_LOCK_WAIT,
            Some("loadouts registry"),
            |table: &mut FleetLoadoutTable| {
                let should_write = match table.machines.get(&normalized.machine) {
                    Some(existing) => normalized.published_at >= existing.published_at,
                    None => true,
                };
                if should_write {
                    table
                        .machines
                        .insert(normalized.machine.clone(), normalized);
                }
                Ok(((), should_write))
            },
        )
    }

    /// Return all stored loadout records ordered by canonical machine ID.
    pub fn load_all(&self) -> Result<Vec<MachineLoadout>, CoreError> {
        let table: FleetLoadoutTable = state_file::load(&self.path)?;
        Ok(table.machines.into_values().collect())
    }

    /// Return only machines that have not been silent longer than 3 minutes at `now`.
    pub fn active_at(&self, now: UnixSeconds) -> Result<Vec<MachineLoadout>, CoreError> {
        Ok(self
            .load_all()?
            .into_iter()
            .filter(|record| !record.is_silent(now))
            .collect())
    }
}

/// Select and rank live machines that satisfy `needs` and are not excluded.
///
/// Ranking order: idle machines (`!busy`) first, freshest `published_at` descending,
/// then canonical `machine` ascending for deterministic routing.
pub fn match_machines_for_needs(
    records: &[MachineLoadout],
    needs: &[String],
    exclude_machines: &[String],
    now: UnixSeconds,
) -> Vec<MachineLoadout> {
    let excluded: BTreeSet<String> = exclude_machines
        .iter()
        .map(|token| canon_machine(token))
        .collect();

    let mut matches: Vec<MachineLoadout> = records
        .iter()
        .filter(|record| !record.is_silent(now))
        .filter(|record| !excluded.contains(&canon_machine(&record.machine)))
        .filter(|record| unmet(needs, &record.loadout).is_empty())
        .cloned()
        .collect();

    matches.sort_by(|left, right| {
        left.loadout
            .busy
            .cmp(&right.loadout.busy)
            .then_with(|| right.published_at.min(now).cmp(&left.published_at.min(now)))
            .then_with(|| left.machine.cmp(&right.machine))
    });
    matches
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_loadout(busy: bool) -> Loadout {
        Loadout {
            read_at: 1_000,
            clis: vec![("git".to_owned(), true)],
            timed_out: Vec::new(),
            models_loaded: Vec::new(),
            toolchains: vec!["rust".to_owned()],
            busy,
            recent_errors: Vec::new(),
        }
    }

    #[test]
    fn silence_and_publish_boundaries_match_spec() {
        let record = MachineLoadout::new("node-a", 1_000, sample_loadout(false)).expect("valid");
        assert!(!record.publish_due(1_059));
        assert!(record.publish_due(1_060));
        assert!(!record.is_silent(1_180));
        assert!(record.is_silent(1_181));
    }

    #[test]
    fn rejects_unsafe_machine_ids() {
        for bad in ["", "../escape", "a/b", "a\\b", "bad\nname"] {
            assert!(MachineLoadout::new(bad, 1_000, sample_loadout(false)).is_err());
        }
    }
}
