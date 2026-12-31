//! GitHub webhook HMAC-SHA256 verification, event filtering, backfill scheduling,
//! and shared snapshot export for `fleet-state`.
//!
//! Pure-Rust FIPS 180-4 SHA-256 and RFC 2104 HMAC-SHA256 are implemented inline
//! so `switchboard-core` requires no external cryptographic dependencies.

use std::collections::{BTreeSet, VecDeque};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::clock::UnixSeconds;
use crate::github::RepoSnapshot;
use crate::unit::lease::TreeEdit;
use crate::CoreError;

const SHA256_H0: [u32; 8] = [
    0x6a09_e667,
    0xbb67_ae85,
    0x3c6e_f372,
    0xa54f_f53a,
    0x510e_527f,
    0x9b05_688c,
    0x1f83_d9ab,
    0x5be0_cd19,
];

const SHA256_K: [u32; 64] = [
    0x428a_2f98,
    0x7137_4491,
    0xb5c0_fbcf,
    0xe9b5_dba5,
    0x3956_c25b,
    0x59f1_11f1,
    0x923f_82a4,
    0xab1c_5ed5,
    0xd807_aa98,
    0x1283_5b01,
    0x2431_85be,
    0x550c_7dc3,
    0x72be_5d74,
    0x80de_b1fe,
    0x9bdc_06a7,
    0xc19b_f174,
    0xe49b_69c1,
    0xefbe_4786,
    0x0fc1_9dc6,
    0x240c_a1cc,
    0x2de9_2c6f,
    0x4a74_84aa,
    0x5cb0_a9dc,
    0x76f9_88da,
    0x983e_5152,
    0xa831_c66d,
    0xb003_27c8,
    0xbf59_7fc7,
    0xc6e0_0bf3,
    0xd5a7_9147,
    0x06ca_6351,
    0x1429_2967,
    0x27b7_0a85,
    0x2e1b_2138,
    0x4d2c_6dfc,
    0x5338_0d13,
    0x650a_7354,
    0x766a_0abb,
    0x81c2_c92e,
    0x9272_2c85,
    0xa2bf_e8a1,
    0xa81a_664b,
    0xc24b_8b70,
    0xc76c_51a3,
    0xd192_e819,
    0xd699_0624,
    0xf40e_3585,
    0x106a_a070,
    0x19a4_c116,
    0x1e37_6c08,
    0x2748_774c,
    0x34b0_bcb5,
    0x391c_0cb3,
    0x4ed8_aa4a,
    0x5b9c_ca4f,
    0x682e_6ff3,
    0x748f_82ee,
    0x78a5_636f,
    0x84c8_7814,
    0x8cc7_0208,
    0x90be_fffa,
    0xa450_6ceb,
    0xbef9_a3f7,
    0xc671_78f2,
];

/// Computes the FIPS 180-4 SHA-256 digest of `data`.
#[must_use]
pub fn sha256(data: &[u8]) -> [u8; 32] {
    let mut state = SHA256_H0;

    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut padded = Vec::with_capacity(data.len() + 9 + (64 - ((data.len() + 9) % 64)) % 64);
    padded.extend_from_slice(data);
    padded.push(0x80);
    while padded.len() % 64 != 56 {
        padded.push(0x00);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in padded.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for (idx, word) in chunk.as_chunks::<4>().0.iter().enumerate() {
            w[idx] = u32::from_be_bytes(*word);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let mut a = state[0];
        let mut b = state[1];
        let mut c = state[2];
        let mut d = state[3];
        let mut e = state[4];
        let mut f = state[5];
        let mut g = state[6];
        let mut h = state[7];

        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(SHA256_K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        state[0] = state[0].wrapping_add(a);
        state[1] = state[1].wrapping_add(b);
        state[2] = state[2].wrapping_add(c);
        state[3] = state[3].wrapping_add(d);
        state[4] = state[4].wrapping_add(e);
        state[5] = state[5].wrapping_add(f);
        state[6] = state[6].wrapping_add(g);
        state[7] = state[7].wrapping_add(h);
    }

    let mut digest = [0u8; 32];
    for (idx, word) in state.iter().enumerate() {
        let start = idx * 4;
        digest[start..start + 4].copy_from_slice(&word.to_be_bytes());
    }
    digest
}

/// Computes the RFC 2104 HMAC-SHA256 authentication code.
#[must_use]
pub fn hmac_sha256(key: &[u8], message: &[u8]) -> [u8; 32] {
    const BLOCK_SIZE: usize = 64;
    let mut key_block = [0u8; BLOCK_SIZE];
    if key.len() > BLOCK_SIZE {
        let hashed = sha256(key);
        key_block[..32].copy_from_slice(&hashed);
    } else {
        key_block[..key.len()].copy_from_slice(key);
    }

    let mut inner = Vec::with_capacity(BLOCK_SIZE + message.len());
    for byte in key_block {
        inner.push(byte ^ 0x36);
    }
    inner.extend_from_slice(message);
    let inner_hash = sha256(&inner);

    let mut outer = [0u8; BLOCK_SIZE + 32];
    for (idx, byte) in key_block.iter().enumerate() {
        outer[idx] = byte ^ 0x5c;
    }
    outer[BLOCK_SIZE..].copy_from_slice(&inner_hash);
    sha256(&outer)
}

/// Encodes `bytes` as lowercase hexadecimal.
#[must_use]
pub fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        out.push(char::from(HEX[usize::from(byte >> 4)]));
        out.push(char::from(HEX[usize::from(byte & 0x0f)]));
    }
    out
}

fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&lhs, &rhs) in a.iter().zip(b.iter()) {
        diff |= lhs ^ rhs;
    }
    diff == 0
}

/// Verifies a GitHub `X-Hub-Signature-256` header against `body` and `secret`.
pub fn verify_github_signature(
    secret: &[u8],
    body: &[u8],
    signature_header: &str,
) -> Result<(), CoreError> {
    if secret.is_empty() {
        return Err(CoreError::Refused(
            "webhook secret must not be empty".to_string(),
        ));
    }

    let Some(hex_sig) = signature_header.strip_prefix("sha256=") else {
        return Err(CoreError::Refused(
            "webhook signature must start with sha256=".to_string(),
        ));
    };

    if hex_sig.len() != 64 || !hex_sig.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(CoreError::Refused(
            "webhook signature must contain 64 hex characters".to_string(),
        ));
    }

    let expected = hex_encode(&hmac_sha256(secret, body));
    let actual_lower = hex_sig.to_ascii_lowercase();
    if !ct_eq(expected.as_bytes(), actual_lower.as_bytes()) {
        return Err(CoreError::Refused("webhook signature mismatch".to_string()));
    }

    Ok(())
}

/// Action returned by [`WebhookReceiver::receive`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum WebhookAction {
    RefreshRepo {
        repo: String,
        event: String,
        delivery_id: String,
    },
    Ping {
        zen: String,
    },
    Ignored {
        event: String,
        reason: String,
    },
}

/// Authenticated GitHub webhook receiver for a secret-checked Funnel endpoint.
#[derive(Debug, Clone)]
pub struct WebhookReceiver {
    expected_path: String,
    secret: Vec<u8>,
    watched_repos: Option<BTreeSet<String>>,
    max_seen_deliveries: usize,
    seen_order: VecDeque<String>,
    seen_set: BTreeSet<String>,
}

impl WebhookReceiver {
    /// Creates a new webhook receiver.
    ///
    /// When `watched_repos` is `Some`, only events for repositories in that set
    /// trigger `WebhookAction::RefreshRepo`.
    #[must_use]
    pub fn new(
        expected_path: impl Into<String>,
        secret: Vec<u8>,
        watched_repos: Option<BTreeSet<String>>,
        max_seen_deliveries: usize,
    ) -> Self {
        Self {
            expected_path: expected_path.into(),
            secret,
            watched_repos,
            max_seen_deliveries,
            seen_order: VecDeque::new(),
            seen_set: BTreeSet::new(),
        }
    }

    /// Validates path, HMAC signature, and delivery uniqueness, then classifies
    /// the GitHub webhook event.
    pub fn receive(
        &mut self,
        path: &str,
        event: &str,
        delivery_id: &str,
        signature_header: &str,
        body: &[u8],
    ) -> Result<WebhookAction, CoreError> {
        if !ct_eq(path.as_bytes(), self.expected_path.as_bytes()) {
            return Err(CoreError::Refused("unexpected webhook path".to_string()));
        }

        verify_github_signature(&self.secret, body, signature_header)?;

        if delivery_id.trim().is_empty() || delivery_id.chars().any(char::is_control) {
            return Err(CoreError::Refused(
                "webhook delivery id must be non-empty and free of control characters".to_string(),
            ));
        }

        if self.seen_set.contains(delivery_id) {
            return Ok(WebhookAction::Ignored {
                event: event.to_string(),
                reason: "duplicate delivery".to_string(),
            });
        }

        let payload: Value = serde_json::from_slice(body)
            .map_err(|err| CoreError::Parse(format!("invalid webhook JSON body: {err}")))?;

        if self.max_seen_deliveries > 0 {
            self.seen_set.insert(delivery_id.to_string());
            self.seen_order.push_back(delivery_id.to_string());
            while self.seen_order.len() > self.max_seen_deliveries {
                if let Some(evicted) = self.seen_order.pop_front() {
                    self.seen_set.remove(&evicted);
                }
            }
        }

        match event {
            "ping" => {
                let zen = payload
                    .get("zen")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                Ok(WebhookAction::Ping { zen })
            }
            "issues"
            | "issue_comment"
            | "pull_request"
            | "pull_request_review"
            | "check_suite"
            | "push" => {
                let Some(repo) = payload
                    .get("repository")
                    .and_then(|value| value.get("full_name"))
                    .and_then(Value::as_str)
                else {
                    return Ok(WebhookAction::Ignored {
                        event: event.to_string(),
                        reason: "missing repository.full_name".to_string(),
                    });
                };

                if !is_valid_repo_name(repo) {
                    return Err(CoreError::Refused(format!(
                        "invalid repository name in webhook payload: {repo}"
                    )));
                }

                if let Some(watched) = &self.watched_repos {
                    if !watched.contains(repo) {
                        return Ok(WebhookAction::Ignored {
                            event: event.to_string(),
                            reason: "repository not watched".to_string(),
                        });
                    }
                }

                Ok(WebhookAction::RefreshRepo {
                    repo: repo.to_string(),
                    event: event.to_string(),
                    delivery_id: delivery_id.to_string(),
                })
            }
            _ => Ok(WebhookAction::Ignored {
                event: event.to_string(),
                reason: "unsupported event".to_string(),
            }),
        }
    }
}

/// Configuration for the nightly full snapshot backfill schedule.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackfillSchedule {
    pub nightly_hour_utc: u8,
}

/// Returns `true` if a backfill is due at `now`.
///
/// Backfill runs immediately at startup (`last_backfill_at.is_none()`), and
/// otherwise once the next `nightly_hour_utc:00:00 UTC` boundary strictly after
/// `last_backfill_at` has passed.
#[must_use]
pub fn backfill_due(
    last_backfill_at: Option<UnixSeconds>,
    now: UnixSeconds,
    nightly_hour_utc: u8,
) -> bool {
    const SECS_PER_DAY: i64 = 86_400;
    const SECS_PER_HOUR: i64 = 3_600;

    let Some(last) = last_backfill_at else {
        return true;
    };

    let hour = i64::from(nightly_hour_utc % 24);
    let day_start = last.div_euclid(SECS_PER_DAY) * SECS_PER_DAY;
    let same_day_boundary = day_start + hour * SECS_PER_HOUR;
    let next_boundary = if same_day_boundary > last {
        same_day_boundary
    } else {
        same_day_boundary + SECS_PER_DAY
    };

    now >= next_boundary
}

fn is_valid_repo_name(repo: &str) -> bool {
    if repo.trim() != repo || repo.chars().any(char::is_control) || repo.contains('\\') {
        return false;
    }
    if repo.contains("..") {
        return false;
    }
    let mut parts = repo.split('/');
    let Some(owner) = parts.next() else {
        return false;
    };
    let Some(name) = parts.next() else {
        return false;
    };
    if parts.next().is_some() || owner.is_empty() || name.is_empty() || owner == "." || name == "."
    {
        return false;
    }
    owner
        .bytes()
        .chain(name.bytes())
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

/// Builds a `fleet-state` [`TreeEdit::Upsert`] for sharing a `RepoSnapshot`.
pub fn shared_snapshot_tree_edit(snapshot: &RepoSnapshot) -> Result<TreeEdit, CoreError> {
    if !is_valid_repo_name(&snapshot.repo) {
        return Err(CoreError::Refused(format!(
            "invalid snapshot repo name: {}",
            snapshot.repo
        )));
    }

    let content = serde_json::to_vec_pretty(snapshot)
        .map_err(|err| CoreError::Parse(format!("failed to serialize repo snapshot: {err}")))?;

    Ok(TreeEdit::Upsert {
        path: format!("snapshots/{}.json", snapshot.repo),
        content,
    })
}
