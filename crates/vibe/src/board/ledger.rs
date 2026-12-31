//! The flow ledger's last moves, and the time stamps that vibe writes.
use std::fs;
use std::io::ErrorKind;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::Value;

/// How many recent transitions a reader gets.
pub(crate) const TRANSITIONS: usize = 5;

/// The time now, in epoch seconds.
pub(crate) fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// What the ledger tells.
pub(crate) struct Ledger {
    pub(crate) transitions: Vec<String>,
    /// The timestamp of the last readable line, in epoch seconds.
    pub(crate) last_ts: Option<u64>,
    /// The file's modification time, in epoch seconds.
    pub(crate) mtime: Option<u64>,
    pub(crate) problem: Option<String>,
}

/// Reads the last [`TRANSITIONS`] moves of the ledger at `path`; a missing file has none.
pub(crate) fn ledger(path: &Path) -> Ledger {
    let mut out = Ledger {
        transitions: Vec::new(),
        last_ts: None,
        mtime: None,
        problem: None,
    };
    if fs::metadata(path).is_ok_and(|meta| !meta.is_file()) {
        out.problem = Some(format!("ledger {}: not a regular file", path.display()));
        return out;
    }
    let text = match fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == ErrorKind::NotFound => return out,
        Err(e) => {
            out.problem = Some(format!("ledger {}: {e}", path.display()));
            return out;
        }
    };
    out.mtime = fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs());
    let events: Vec<(String, String, String)> = text
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .filter_map(|v| {
            let field = |k: &str| v.get(k).and_then(Value::as_str).map(str::to_owned);
            Some((field("ts")?, field("from")?, field("to")?))
        })
        .collect();
    out.last_ts = events.last().and_then(|(ts, _, _)| parse_ts(ts));
    let skip = events.len().saturating_sub(TRANSITIONS);
    out.transitions = events
        .into_iter()
        .skip(skip)
        .map(|(ts, from, to)| format!("{ts} {from} -> {to}"))
        .collect();
    out
}

/// Epoch seconds of `YYYY-MM-DDTHH:MM:SSZ`; `None` for any other shape.
pub(crate) fn parse_ts(ts: &str) -> Option<u64> {
    let b = ts.as_bytes();
    if b.len() != 20
        || b[4] != b'-'
        || b[7] != b'-'
        || b[10] != b'T'
        || b[13] != b':'
        || b[16] != b':'
        || b[19] != b'Z'
    {
        return None;
    }
    let num = |a: usize, z: usize| ts.get(a..z)?.parse::<i64>().ok();
    let (y, m, d) = (num(0, 4)?, num(5, 7)?, num(8, 10)?);
    let (h, mi, s) = (num(11, 13)?, num(14, 16)?, num(17, 19)?);
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) || h > 23 || mi > 59 || s > 60 {
        return None;
    }
    // Howard Hinnant's days_from_civil.
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    u64::try_from(days * 86_400 + h * 3_600 + mi * 60 + s).ok()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use super::{ledger, parse_ts};

    #[test]
    fn a_session_line_is_not_a_transition() {
        let root = vibe_core::testscratch::scratch("vibe", "ledger-session-line");
        let path = root.join("ledger.jsonl");
        std::fs::write(
            &path,
            "{\"ts\":\"2026-01-01T00:00:00Z\",\"kind\":\"transition\",\"from\":\"idle\",\"to\":\"quick.fix\"}\n\
             {\"ts\":\"2026-01-02T00:00:00Z\",\"kind\":\"hook\",\"session\":\"s\"}\n",
        )
        .expect("ledger");
        let read = ledger(&path);
        assert_eq!(read.transitions, ["2026-01-01T00:00:00Z idle -> quick.fix"]);
        assert_eq!(read.last_ts, parse_ts("2026-01-01T00:00:00Z"));
        assert_eq!(read.problem, None);
    }

    #[test]
    fn parses_rfc3339_seconds() {
        assert_eq!(parse_ts("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(parse_ts("2000-03-01T00:00:01Z"), Some(951_868_801));
        assert_eq!(parse_ts("2026-11-29T10:00:00"), None);
        assert_eq!(parse_ts("2026-13-29T10:00:00Z"), None);
        assert_eq!(parse_ts("garbage"), None);
    }
}
