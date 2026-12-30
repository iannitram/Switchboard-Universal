//! SKY-9: the priority copy (`priority.json` in the app data folder). Switchboard writes the copy
//! itself when I pick the repos (`write`); such a copy carries `"picked": true` and never goes
//! stale. A copy with no `picked` was made elsewhere (e.g. from the priority board in fleet-state)
//! and is stale after `STALE_DAYS` days.
//!
//! The copy: JSON `{"updated_at": "<RFC 3339>", "order": ["owner/repo", ...], "picked": true}`.

use crate::clock::UnixSeconds;
use crate::sky::model::PRIORITY_FILE;
use crate::CoreError;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::path::Path;

/// Older than this and a copy made elsewhere becomes a Waiting on you item.
pub const STALE_DAYS: i64 = 7;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PriorityCopy {
    pub updated_at: UnixSeconds,
    pub order: Vec<String>,
    /// True when Switchboard wrote the list because I picked the repos; false for a copy made
    /// elsewhere.
    pub picked: bool,
}

/// Read the copy. Bad JSON, a missing or mistyped field, or a time that is not RFC 3339 is a
/// `CoreError::Parse`. `picked` is true only when JSON `picked` is the boolean `true`; missing or
/// any other value is `false` and is no error.
pub fn parse(json: &str) -> Result<PriorityCopy, CoreError> {
    let value: Value =
        serde_json::from_str(json).map_err(|e| CoreError::Parse(format!("priority copy: {e}")))?;
    let time = value
        .get("updated_at")
        .and_then(|v| v.as_str())
        .ok_or_else(|| CoreError::Parse("priority copy: updated_at must be a string".into()))?;
    let order = value
        .get("order")
        .and_then(|v| v.as_array())
        .ok_or_else(|| CoreError::Parse("priority copy: order must be an array".into()))?
        .iter()
        .map(|v| {
            v.as_str()
                .map(str::to_string)
                .ok_or_else(|| CoreError::Parse("priority copy: order must hold strings".into()))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let picked = value.get("picked").and_then(Value::as_bool) == Some(true);
    Ok(PriorityCopy {
        updated_at: parse_rfc3339(time)?,
        order,
        picked,
    })
}

/// Check that every entry is a unique `owner/name` with ASCII letters, digits, `-`, `_` and `.`
/// in both non-empty parts. An empty slice is allowed.
pub fn check_order(order: &[String]) -> Result<(), CoreError> {
    let mut seen = HashSet::new();
    for entry in order {
        let valid_part = |s: &str| {
            !s.is_empty()
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
        };
        let valid = match entry.split_once('/') {
            Some((owner, name)) => !name.contains('/') && valid_part(owner) && valid_part(name),
            None => false,
        };
        if !valid {
            return Err(CoreError::Refused(format!(
                "repos: `{entry}` is not owner/name"
            )));
        }
        if !seen.insert(entry.as_str()) {
            return Err(CoreError::Refused(format!(
                "repos: `{entry}` is listed twice"
            )));
        }
    }
    Ok(())
}

/// Write `<data_dir>/priority.json` whole with `"picked": true` after checking `order`.
/// A refusal writes nothing.
pub fn write(
    data_dir: &Path,
    order: &[String],
    now: UnixSeconds,
) -> Result<PriorityCopy, CoreError> {
    check_order(order)?;
    let path = data_dir.join(PRIORITY_FILE);
    let value = json!({
        "updated_at": rfc3339(now),
        "order": order,
        "picked": true,
    });
    crate::state_file::save(&path, &value)?;
    Ok(PriorityCopy {
        updated_at: now,
        order: order.to_vec(),
        picked: true,
    })
}

/// Read `<data_dir>/priority.json`: `Ok(None)` when missing, `parse`'s result otherwise, and
/// `CoreError::Io("<path>: <e>")` on any other read error.
pub fn read(data_dir: &Path) -> Result<Option<PriorityCopy>, CoreError> {
    let path = data_dir.join(PRIORITY_FILE);
    match std::fs::read_to_string(&path) {
        Ok(text) => parse(&text).map(Some),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(CoreError::Io(format!("{}: {e}", path.display()))),
    }
}

/// The repos I picked, when `priority.json` holds a picked list; `None` when there is no file,
/// when it does not read or parse, or when it is a copy made elsewhere.
pub fn watched(data_dir: &Path) -> Option<Vec<String>> {
    read(data_dir)
        .ok()
        .flatten()
        .filter(|c| c.picked)
        .map(|c| c.order)
}

/// Age in whole days at `now`.
pub fn age_days(copy: &PriorityCopy, now: UnixSeconds) -> i64 {
    (now - copy.updated_at).max(0).div_euclid(86_400)
}

/// SKY-9: the line `sky` prints for the copy's age in days (`None` without a copy):
/// `priority copy: <n> days old`, or `priority copy: none`.
pub fn age_line(age_days: Option<i64>) -> String {
    match age_days {
        Some(1) => "priority copy: 1 day old\n".to_string(),
        Some(days) => format!("priority copy: {days} days old\n"),
        None => "priority copy: none\n".to_string(),
    }
}

pub fn is_stale(copy: &PriorityCopy, now: UnixSeconds) -> bool {
    !copy.picked && now - copy.updated_at > STALE_DAYS * 86_400
}

/// `secs` since the epoch as `YYYY-MM-DDTHH:MM:SSZ` (same civil-date arithmetic as `backup.rs`).
fn rfc3339(secs: UnixSeconds) -> String {
    let days = secs.div_euclid(86_400);
    let rest = secs.rem_euclid(86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

/// `YYYY-MM-DDTHH:MM:SS`, optional `.digits` (dropped), then `Z` or `+HH:MM` / `-HH:MM`.
/// Returns Unix seconds in UTC.
fn parse_rfc3339(s: &str) -> Result<UnixSeconds, CoreError> {
    let bad = || CoreError::Parse(format!("priority copy: updated_at is not RFC 3339: {s}"));
    let b = s.as_bytes();
    if b.len() < 19
        || b[4] != b'-'
        || b[7] != b'-'
        || b[10] != b'T'
        || b[13] != b':'
        || b[16] != b':'
    {
        return Err(bad());
    }
    let (Some(y), Some(m), Some(d), Some(h), Some(mi), Some(sec)) = (
        digits(&b[0..4]),
        digits(&b[5..7]),
        digits(&b[8..10]),
        digits(&b[11..13]),
        digits(&b[14..16]),
        digits(&b[17..19]),
    ) else {
        return Err(bad());
    };
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) || h > 23 || mi > 59 || sec > 59 {
        return Err(bad());
    }

    let mut i = 19;
    if b.get(i) == Some(&b'.') {
        i += 1;
        let start = i;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        if i == start {
            return Err(bad());
        }
    }

    let offset: i64 = match &b[i..] {
        b"Z" => 0,
        [sign @ (b'+' | b'-'), h1, h2, b':', m1, m2] => {
            match (digits(&[*h1, *h2]), digits(&[*m1, *m2])) {
                (Some(oh), Some(om)) if oh <= 23 && om <= 59 => {
                    let secs = oh * 3_600 + om * 60;
                    if *sign == b'+' {
                        secs
                    } else {
                        -secs
                    }
                }
                _ => return Err(bad()),
            }
        }
        _ => return Err(bad()),
    };

    let local = days_from_civil(y, m, d) * 86_400 + h * 3_600 + mi * 60 + sec;
    Ok(local - offset)
}

fn digits(b: &[u8]) -> Option<i64> {
    if b.is_empty() || !b.iter().all(u8::is_ascii_digit) {
        return None;
    }
    Some(b.iter().fold(0, |acc, d| acc * 10 + i64::from(d - b'0')))
}

fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * ((m + 9) % 12) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}
