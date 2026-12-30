//! Shared per-pool quota lock and `429` `Retry-After` backoff across processes (#494, part 1).
//!
//! Adapted with attribution from `storytold/craft-ai-integrations` (MIT OR Apache-2.0) onto
//! Switchboard's `lock::FileLock` and `lock::write_whole`. Every process sharing `<ledger_dir>`
//! (the desktop app, the CLI, `switchboard mcp`, and fleet jobs) acquires
//! `<ledger_dir>/quota-<slug>.target.switchboard-lock` before calling an upstream quota pool and
//! checks `<ledger_dir>/quota-<slug>.backoff.json` so a `429` `Retry-After` pauses all callers
//! until `retry_at`.

use crate::clock::{Clock, UnixSeconds};
use crate::lock::{write_whole, FileLock};
use crate::CoreError;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Default bound a caller waits to acquire a pool's quota lock (#418: 10 s).
pub const QUOTA_LOCK_WAIT: Duration = Duration::from_secs(10);

/// Persisted `429` backoff deadline for one quota pool.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackoffRecord {
    pub pool: String,
    pub retry_at: UnixSeconds,
    pub retry_after_secs: u64,
}

/// Outcome of an upstream call guarded by [`with_pool_quota`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QuotaCallError {
    RateLimited {
        retry_after_secs: u64,
        message: String,
    },
    Other(CoreError),
}

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

/// Collision-free file stem for `pool`: sanitized readable prefix plus 64-bit FNV-1a hex suffix of
/// the trimmed canonical pool name so `"a/b"`, `"a_b"`, and case variants never collide.
pub fn pool_slug(pool: &str) -> Result<String, CoreError> {
    let trimmed = pool.trim();
    if trimmed.is_empty() {
        return Err(CoreError::Parse("quota pool name is empty".to_string()));
    }
    let readable: String = trimmed
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let hash = fnv1a_64(trimmed.as_bytes());
    Ok(format!("{readable}-{hash:016x}"))
}

/// The lock target file `<ledger_dir>/quota-<slug>.target` whose `.switchboard-lock` serializes
/// calls on `pool`.
pub fn quota_target(ledger_dir: &Path, pool: &str) -> Result<PathBuf, CoreError> {
    Ok(ledger_dir.join(format!("quota-{}.target", pool_slug(pool)?)))
}

/// The atomic JSON backoff file `<ledger_dir>/quota-<slug>.backoff.json`.
pub fn backoff_path(ledger_dir: &Path, pool: &str) -> Result<PathBuf, CoreError> {
    Ok(ledger_dir.join(format!("quota-{}.backoff.json", pool_slug(pool)?)))
}

/// Parse an HTTP `Retry-After` integer seconds value, either bare (`"15"`) or as a header line
/// (`"Retry-After: 15"`).
pub fn parse_retry_after(raw: &str) -> Option<u64> {
    let trimmed = raw.trim();
    let rest = if trimmed.len() >= "retry-after:".len()
        && trimmed[.."retry-after:".len()].eq_ignore_ascii_case("retry-after:")
    {
        trimmed["retry-after:".len()..].trim()
    } else {
        trimmed
    };
    rest.parse::<u64>().ok()
}

/// Read the active backoff file for `pool`, returning `Ok(None)` when none exists.
pub fn read_backoff(ledger_dir: &Path, pool: &str) -> Result<Option<BackoffRecord>, CoreError> {
    let path = backoff_path(ledger_dir, pool)?;
    match std::fs::read_to_string(&path) {
        Ok(text) => serde_json::from_str::<BackoffRecord>(&text)
            .map(Some)
            .map_err(|e| CoreError::Parse(format!("{}: {e}", path.display()))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(CoreError::Io(format!("{}: {e}", path.display()))),
    }
}

fn record_retry_after_locked(
    ledger_dir: &Path,
    pool: &str,
    now: UnixSeconds,
    retry_after_secs: u64,
) -> Result<BackoffRecord, CoreError> {
    let delta = i64::try_from(retry_after_secs).unwrap_or(i64::MAX);
    let new_retry_at = now.saturating_add(delta);
    if let Some(existing) = read_backoff(ledger_dir, pool)? {
        if existing.retry_at > new_retry_at {
            return Ok(existing);
        }
    }
    let record = BackoffRecord {
        pool: pool.trim().to_string(),
        retry_at: new_retry_at,
        retry_after_secs,
    };
    let mut json = serde_json::to_string_pretty(&record)
        .map_err(|e| CoreError::Parse(format!("quota backoff json: {e}")))?;
    json.push('\n');
    let path = backoff_path(ledger_dir, pool)?;
    write_whole(&path, json.as_bytes())?;
    Ok(record)
}

/// Record a `429` `Retry-After` deadline under the pool's `FileLock`, keeping a later existing
/// deadline if one is already recorded.
pub fn record_retry_after(
    ledger_dir: &Path,
    pool: &str,
    now: UnixSeconds,
    retry_after_secs: u64,
) -> Result<BackoffRecord, CoreError> {
    std::fs::create_dir_all(ledger_dir)
        .map_err(|e| CoreError::Io(format!("{}: {e}", ledger_dir.display())))?;
    let target = quota_target(ledger_dir, pool)?;
    let _guard = FileLock::take_for(
        &target,
        QUOTA_LOCK_WAIT,
        &format!("pool {} quota", pool.trim()),
    )?;
    record_retry_after_locked(ledger_dir, pool, now, retry_after_secs)
}

/// Serialize `call` on `pool` across processes via `FileLock`, waiting out any active `429`
/// `Retry-After` backoff first and writing a fresh backoff file if `call` is rate-limited.
pub fn with_pool_quota<T>(
    ledger_dir: &Path,
    pool: &str,
    lock_wait: Duration,
    clock: &dyn Clock,
    sleep: &dyn Fn(Duration),
    call: impl FnOnce() -> Result<T, QuotaCallError>,
) -> Result<T, CoreError> {
    std::fs::create_dir_all(ledger_dir)
        .map_err(|e| CoreError::Io(format!("{}: {e}", ledger_dir.display())))?;
    let target = quota_target(ledger_dir, pool)?;
    let _guard = FileLock::take_for(&target, lock_wait, &format!("pool {} quota", pool.trim()))?;
    while let Some(backoff) = read_backoff(ledger_dir, pool)? {
        let now = clock.now();
        if backoff.retry_at <= now {
            break;
        }
        let wait_secs = u64::try_from(backoff.retry_at - now).unwrap_or(0);
        sleep(Duration::from_secs(wait_secs));
        if clock.now() <= now {
            return Err(CoreError::Refused(format!(
                "pool {} is in Retry-After backoff until {}",
                pool.trim(),
                backoff.retry_at
            )));
        }
    }
    match call() {
        Ok(value) => Ok(value),
        Err(QuotaCallError::RateLimited {
            retry_after_secs,
            message,
        }) => {
            record_retry_after_locked(ledger_dir, pool, clock.now(), retry_after_secs)?;
            Err(CoreError::Refused(message))
        }
        Err(QuotaCallError::Other(err)) => Err(err),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::FixedClock;
    use crate::lock::run_tag;

    fn temp_dir(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("sb-quota-{label}-{}", run_tag()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn pool_slug_sanitizes_avoids_collisions_and_refuses_blank() {
        let slug = pool_slug("pool-a").unwrap();
        assert!(slug.starts_with("pool-a-"), "{slug}");
        assert_ne!(pool_slug("a/b").unwrap(), pool_slug("a_b").unwrap());
        assert_ne!(pool_slug("OpenAI").unwrap(), pool_slug("openai").unwrap());
        assert_eq!(pool_slug("  pool-a ").unwrap(), slug);
        assert!(matches!(pool_slug("   "), Err(CoreError::Parse(_))));
    }

    #[test]
    fn parse_retry_after_handles_plain_and_header_forms() {
        assert_eq!(parse_retry_after("2"), Some(2));
        assert_eq!(parse_retry_after("  15  "), Some(15));
        assert_eq!(parse_retry_after("Retry-After: 7"), Some(7));
        assert_eq!(parse_retry_after("retry-after: 0"), Some(0));
        assert_eq!(parse_retry_after("not-a-number"), None);
    }

    #[test]
    fn record_retry_after_trims_pool_and_keeps_later_deadline() {
        let dir = temp_dir("later");
        let first = record_retry_after(&dir, " pool-a ", 100, 10).unwrap();
        assert_eq!(first.pool, "pool-a");
        assert_eq!(first.retry_at, 110);
        let earlier = record_retry_after(&dir, "pool-a", 102, 2).unwrap();
        assert_eq!(earlier.retry_at, 110);
        let later = record_retry_after(&dir, "pool-a", 105, 20).unwrap();
        assert_eq!(later.retry_at, 125);
        assert_eq!(read_backoff(&dir, "pool-a").unwrap(), Some(later));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn read_backoff_reports_corrupt_json() {
        let dir = temp_dir("corrupt");
        std::fs::write(backoff_path(&dir, "pool-a").unwrap(), "{bad").unwrap();
        assert!(matches!(
            read_backoff(&dir, "pool-a"),
            Err(CoreError::Parse(_))
        ));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn fixed_clock_does_not_loop_forever_during_backoff() {
        let dir = temp_dir("fixed");
        let clock = FixedClock::at(1000);
        record_retry_after(&dir, "pool-a", 1000, 5).unwrap();
        let slept = std::cell::Cell::new(None);
        let err = with_pool_quota(
            &dir,
            "pool-a",
            QUOTA_LOCK_WAIT,
            &clock,
            &|d| slept.set(Some(d)),
            || -> Result<(), QuotaCallError> { panic!("must not call upstream") },
        )
        .unwrap_err();
        assert_eq!(slept.get(), Some(Duration::from_secs(5)));
        assert!(err.to_string().contains("1005"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
