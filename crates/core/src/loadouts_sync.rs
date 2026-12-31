use std::collections::{BTreeMap, BTreeSet};

use crate::abilities::canon_machine;
use crate::clock::UnixSeconds;
use crate::it::Loadout;
use crate::loadouts::{LoadoutRegistry, MachineLoadout};
use crate::unit::lease::TreeEdit;
use crate::CoreError;

/// Outcome of a single loadout heartbeat tick.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeartbeatDecision {
    pub machine: String,
    pub published: bool,
    pub edit: Option<TreeEdit>,
    pub active_machines: Vec<String>,
    pub evicted_silent: Vec<String>,
}

/// Hydrates remote loadout JSON blobs into `registry`.
///
/// Keys may be either `"loadouts/<machine>.json"` or `"<machine>"`. Refuses any entry whose
/// canonical key machine does not match the payload's `machine` field.
///
/// # Errors
/// Returns [`CoreError::Refused`] on invalid or mismatched keys, or any parse/storage error.
pub fn hydrate_remote_loadouts(
    registry: &LoadoutRegistry,
    remote_blobs: &BTreeMap<String, Vec<u8>>,
) -> Result<usize, CoreError> {
    let mut seen_machines = BTreeSet::new();
    let mut records = Vec::with_capacity(remote_blobs.len());
    for (key, bytes) in remote_blobs {
        let key_machine = parse_loadout_key_machine(key)?;
        if !seen_machines.insert(key_machine.clone()) {
            return Err(CoreError::Refused(format!(
                "duplicate canonical machine {key_machine:?} in remote_blobs"
            )));
        }
        let record = MachineLoadout::from_json_bytes(bytes)?;
        if key_machine != record.machine {
            return Err(CoreError::Refused(format!(
                "loadout key {key:?} targets {key_machine:?} but payload declares {:?}",
                record.machine
            )));
        }
        records.push(record);
    }
    let hydrated = records.len();
    for record in records {
        registry.upsert(record)?;
    }
    Ok(hydrated)
}

/// Runs one heartbeat evaluation tick for `machine` against `registry` and `remote_blobs`.
///
/// Publishes a new snapshot if `force` is true, if no prior record exists for the canonical
/// machine name, or if the prior record reports `publish_due(now)`.
///
/// # Errors
/// Returns any validation, hydration, registry, or serialization error.
pub fn tick_loadout_heartbeat(
    registry: &LoadoutRegistry,
    machine: &str,
    mut fresh_loadout: Loadout,
    remote_blobs: &BTreeMap<String, Vec<u8>>,
    force: bool,
    now: UnixSeconds,
) -> Result<HeartbeatDecision, CoreError> {
    let canon = MachineLoadout::new(machine, now, fresh_loadout.clone())?.machine;
    hydrate_remote_loadouts(registry, remote_blobs)?;

    let existing = registry
        .load_all()?
        .into_iter()
        .find(|rec| rec.machine == canon);
    let should_publish = force || existing.is_none_or(|prev| prev.publish_due(now));

    let edit = if should_publish {
        fresh_loadout.read_at = now;
        let record = MachineLoadout::new(&canon, now, fresh_loadout)?;
        registry.upsert(record.clone())?;
        Some(record.to_tree_edit()?)
    } else {
        None
    };

    let mut active = BTreeSet::new();
    let mut evicted = BTreeSet::new();
    for rec in registry.load_all()? {
        if rec.is_silent(now) {
            evicted.insert(rec.machine);
        } else {
            active.insert(rec.machine);
        }
    }

    Ok(HeartbeatDecision {
        machine: canon,
        published: should_publish,
        edit,
        active_machines: active.into_iter().collect(),
        evicted_silent: evicted.into_iter().collect(),
    })
}

fn parse_loadout_key_machine(key: &str) -> Result<String, CoreError> {
    let raw_name = if let Some(rest) = key.strip_prefix("loadouts/") {
        rest.strip_suffix(".json").ok_or_else(|| {
            CoreError::Refused(format!("loadout path {key:?} must end with '.json'"))
        })?
    } else {
        key
    };
    if raw_name.trim().is_empty()
        || raw_name != raw_name.trim()
        || raw_name == "."
        || raw_name.contains("..")
        || raw_name.contains('/')
        || raw_name.contains('\\')
        || raw_name.chars().any(char::is_control)
    {
        return Err(CoreError::Refused(format!(
            "invalid loadout machine key {key:?}"
        )));
    }
    let canon = canon_machine(raw_name);
    if canon.trim().is_empty() {
        return Err(CoreError::Refused(format!(
            "invalid canonical machine for key {key:?}"
        )));
    }
    Ok(canon)
}
