//! Persistent `X-GitHub-Delivery` replay deduplicator and leased `fleet-state`
//! webhook publisher.
//!
//! Enforces strict ordering so unauthenticated or forged webhook requests can
//! never poison or evict genuine delivery IDs from the ledger, and transient
//! apply or lease errors never permanently drop a delivery ID before it lands.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::clock::UnixSeconds;
use crate::github::webhooks::{WebhookAction, WebhookReceiver};
use crate::github::webhooks_apply::{apply_webhook_payload, WebhookApplyOutcome};
use crate::github::RepoSnapshot;
use crate::lock::FileLock;
use crate::state_file;
use crate::unit::lease::{LeaseOutcome, LeaseStore};
use crate::CoreError;

/// Default maximum number of seen `X-GitHub-Delivery` IDs retained in the ledger.
pub const DEFAULT_MAX_DELIVERY_IDS: usize = 1_024;

/// Maximum allowed length for a `X-GitHub-Delivery` identifier.
const MAX_DELIVERY_ID_LEN: usize = 128;

/// Lock wait timeout for `<data_dir>/webhooks/deliveries.json`.
const DELIVERY_LOCK_WAIT: Duration = Duration::from_secs(10);

/// Holder label written to the delivery ledger lock file.
const DELIVERY_LOCK_HOLDER: &str = "webhook delivery deduplication";

/// Persistent FIFO ledger of processed `X-GitHub-Delivery` identifiers.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WebhookDeliveryLedger {
    pub seen_order: Vec<String>,
}

/// File-backed delivery ID store at `<data_dir>/webhooks/deliveries.json`.
#[derive(Debug, Clone)]
pub struct WebhookDeliveryStore {
    path: PathBuf,
    max_entries: usize,
}

impl WebhookDeliveryStore {
    /// Creates a new store backed by `<data_dir>/webhooks/deliveries.json`.
    ///
    /// # Errors
    /// Returns [`CoreError::Refused`] when `max_entries == 0`.
    pub fn new(data_dir: &Path, max_entries: usize) -> Result<Self, CoreError> {
        if max_entries == 0 {
            return Err(CoreError::Refused(
                "webhook delivery ledger max_entries must be greater than zero".to_string(),
            ));
        }
        Ok(Self {
            path: data_dir.join("webhooks").join("deliveries.json"),
            max_entries,
        })
    }

    /// Returns the path to the persistent ledger file.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Returns the configured FIFO retention cap.
    #[must_use]
    pub fn max_entries(&self) -> usize {
        self.max_entries
    }

    /// Loads the current ledger snapshot from disk without taking a lock.
    pub fn load(&self) -> Result<WebhookDeliveryLedger, CoreError> {
        state_file::load(&self.path)
    }

    fn ensure_parent(&self) -> Result<(), CoreError> {
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|err| CoreError::Io(format!("{}: {err}", self.path.display())))?;
        }
        Ok(())
    }

    fn record_in_ledger(
        &self,
        ledger: &mut WebhookDeliveryLedger,
        delivery_id: &str,
    ) -> Result<(), CoreError> {
        ledger.seen_order.push(delivery_id.to_string());
        if ledger.seen_order.len() > self.max_entries {
            let excess = ledger.seen_order.len() - self.max_entries;
            ledger.seen_order.drain(0..excess);
        }
        state_file::save(&self.path, ledger)
    }
}

/// Result of authenticating, deduplicating, applying, and optionally publishing
/// a single incoming GitHub webhook delivery.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VerifiedDeliveryOutcome {
    DuplicateDelivery {
        delivery_id: String,
    },
    IgnoredPath,
    PingAck {
        delivery_id: String,
    },
    Applied {
        delivery_id: String,
        outcome: WebhookApplyOutcome,
        lease: Option<LeaseOutcome>,
    },
}

/// Validates a GitHub `X-GitHub-Delivery` identifier.
///
/// Must be non-empty, have no surrounding whitespace, be at most 128 ASCII
/// graphic (printable non-whitespace) characters, and contain no path separators.
pub fn validate_delivery_id(delivery_id: &str) -> Result<(), CoreError> {
    if delivery_id.is_empty() {
        return Err(CoreError::Refused(
            "webhook delivery id must not be empty".to_string(),
        ));
    }
    if delivery_id != delivery_id.trim() {
        return Err(CoreError::Refused(
            "webhook delivery id must not have surrounding whitespace".to_string(),
        ));
    }
    if delivery_id.len() > MAX_DELIVERY_ID_LEN {
        return Err(CoreError::Refused(format!(
            "webhook delivery id exceeds maximum length of {MAX_DELIVERY_ID_LEN} characters"
        )));
    }
    if !delivery_id
        .bytes()
        .all(|b| b.is_ascii_graphic() && b != b'/' && b != b'\\')
    {
        return Err(CoreError::Refused(
            "webhook delivery id must contain only ASCII printable non-whitespace characters without path separators".to_string(),
        ));
    }
    Ok(())
}

/// Verifies an incoming GitHub webhook delivery, deduplicates against the
/// persistent ledger, applies state changes atomically to a cloned snapshot,
/// optionally commits the resulting `TreeEdit` via `lease_store`, and records
/// the delivery ID only after all side effects succeed.
#[allow(clippy::too_many_arguments)]
pub fn process_and_publish_webhook(
    receiver: &WebhookReceiver,
    delivery_store: &WebhookDeliveryStore,
    snapshot: &mut RepoSnapshot,
    lease_store: Option<&LeaseStore>,
    holder: &str,
    request_path: &str,
    event: &str,
    delivery_id: &str,
    signature_header: Option<&str>,
    body: &[u8],
    received_at: UnixSeconds,
) -> Result<VerifiedDeliveryOutcome, CoreError> {
    validate_delivery_id(delivery_id)?;

    let Some(sig) = signature_header else {
        return Err(CoreError::Refused(
            "missing webhook signature header".to_string(),
        ));
    };

    if lease_store.is_some() && holder.trim().is_empty() {
        return Err(CoreError::Refused(
            "lease holder must not be empty when publishing to fleet-state".to_string(),
        ));
    }

    // Verify path and HMAC signature against a cloned receiver before touching
    // the persistent ledger so unauthenticated packets can never poison or
    // evict real delivery IDs.
    let mut rx = receiver.clone();
    let action = match rx.receive(request_path, event, delivery_id, sig, body) {
        Ok(action) => action,
        Err(CoreError::Refused(msg)) if msg == "unexpected webhook path" => {
            return Ok(VerifiedDeliveryOutcome::IgnoredPath);
        }
        Err(err) => return Err(err),
    };

    match action {
        WebhookAction::Ping { .. } => {
            delivery_store.ensure_parent()?;
            let _lock = FileLock::take_for(
                delivery_store.path(),
                DELIVERY_LOCK_WAIT,
                DELIVERY_LOCK_HOLDER,
            )?;
            let mut ledger = delivery_store.load()?;
            if ledger.seen_order.iter().any(|id| id == delivery_id) {
                return Ok(VerifiedDeliveryOutcome::DuplicateDelivery {
                    delivery_id: delivery_id.to_string(),
                });
            }
            delivery_store.record_in_ledger(&mut ledger, delivery_id)?;
            Ok(VerifiedDeliveryOutcome::PingAck {
                delivery_id: delivery_id.to_string(),
            })
        }
        WebhookAction::Ignored { reason, .. } if reason == "duplicate delivery" => {
            Ok(VerifiedDeliveryOutcome::DuplicateDelivery {
                delivery_id: delivery_id.to_string(),
            })
        }
        WebhookAction::Ignored { .. } => Ok(VerifiedDeliveryOutcome::IgnoredPath),
        WebhookAction::RefreshRepo {
            event: verified_event,
            ..
        } => {
            let payload: Value = serde_json::from_slice(body)
                .map_err(|err| CoreError::Parse(format!("invalid webhook JSON body: {err}")))?;

            delivery_store.ensure_parent()?;
            let _lock = FileLock::take_for(
                delivery_store.path(),
                DELIVERY_LOCK_WAIT,
                DELIVERY_LOCK_HOLDER,
            )?;
            let mut ledger = delivery_store.load()?;
            if ledger.seen_order.iter().any(|id| id == delivery_id) {
                return Ok(VerifiedDeliveryOutcome::DuplicateDelivery {
                    delivery_id: delivery_id.to_string(),
                });
            }

            let mut working = snapshot.clone();
            let outcome =
                apply_webhook_payload(&mut working, &verified_event, &payload, received_at)?;

            let lease = if let (Some(store), Some(edit)) = (lease_store, outcome.tree_edit.as_ref())
            {
                let message = format!(
                    "webhook({verified_event}): {delivery_id} by {}",
                    holder.trim()
                );
                let tx_token = format!("webhook-{delivery_id}");
                let result =
                    store.transact(std::slice::from_ref(edit), &message, Some(&tx_token))?;
                if let LeaseOutcome::Conflict { path, reason } = &result {
                    return Err(CoreError::Refused(format!(
                        "fleet-state lease conflict at {path}: {reason}"
                    )));
                }
                Some(result)
            } else {
                None
            };

            delivery_store.record_in_ledger(&mut ledger, delivery_id)?;
            *snapshot = working;

            Ok(VerifiedDeliveryOutcome::Applied {
                delivery_id: delivery_id.to_string(),
                outcome,
                lease,
            })
        }
    }
}
