//! BUD-1, BUD-3, BUD-4: the Budget read model: the pool rows and Claude's reading, as fleet last
//! recorded them or after a refresh. Nothing is left out of this read today, so it has no
//! warnings; anything that does not read is the error.

use serde::Serialize;

use super::Warning;
use crate::budget::{self, BudgetSnapshot};
use crate::clock::Clock;
use crate::fleet::FleetBridge;
use crate::CoreError;

/// Serializes as `{"rows": [...], "claude": ..., "warnings": []}`.
#[derive(Debug, Serialize)]
pub struct BudgetAnswer {
    #[serde(flatten)]
    pub snapshot: BudgetSnapshot,
    pub warnings: Vec<Warning>,
}

impl From<BudgetSnapshot> for BudgetAnswer {
    fn from(snapshot: BudgetSnapshot) -> Self {
        BudgetAnswer {
            snapshot,
            warnings: Vec::new(),
        }
    }
}

/// The answer as fleet last recorded it (`budget::read_with_claude`).
pub fn load(fleet: &FleetBridge, clock: &dyn Clock) -> Result<BudgetAnswer, CoreError> {
    budget::read_with_claude(fleet, clock).map(BudgetAnswer::from)
}

/// The answer after every pool with a reader is re-read (`budget::refresh_with_claude`).
pub fn refresh(fleet: &FleetBridge, clock: &dyn Clock) -> Result<BudgetAnswer, CoreError> {
    budget::refresh_with_claude(fleet, clock).map(BudgetAnswer::from)
}
