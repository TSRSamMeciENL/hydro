//! Audit log: every security-relevant action as one JSON line in `<state>/audit.jsonl`, rotated at 10 MB into
//! `audit.1.jsonl` (one generation kept). Events never carry keys, tokens, codes or file contents.

use std::borrow::Cow;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::Context;
use axum::http::StatusCode;
use hydro_proto::{AuditActor, AuditEvent};
use serde::Deserialize;
use serde_json::Value;

use crate::api::ApiErr;
use crate::auth::Peer;

const FILE: &str = "audit.jsonl";
const PREVIOUS_FILE: &str = "audit.1.jsonl";
/// A log this large moves to `audit.1.jsonl` before the next event.
const ROTATE_AT: u64 = 10 * 1024 * 1024;
/// A device's first request after this long without activity is a new sign-in.
pub const SIGNIN_IDLE: Duration = Duration::from_secs(30 * 60);
const DEFAULT_LIMIT: usize = 100;
const MAX_LIMIT: usize = 1000;
/// Longest string kept in an event's `detail`, in characters: callers control some of them (e.g. the path of a
/// failed sign-in), and unbounded ones could flood the log.
const MAX_DETAIL_CHARS: usize = 1024;

pub struct Audit {
    path: PathBuf,
    previous: PathBuf,
    /// The last `at` written, in milliseconds since the epoch; also serializes appends, rotation and reads.
    last_ms: Mutex<u64>,
}

impl Audit {
    pub fn new(dir: &Path) -> Self {
        Self { path: dir.join(FILE), previous: dir.join(PREVIOUS_FILE), last_ms: Mutex::new(0) }
    }

    /// Appends an event at `now`, made later than the previous one if needed so `at` is strictly increasing.
    /// A failed write is logged and otherwise ignored: it never fails the request being audited.
    pub fn record(&self, now: SystemTime, kind: &str, actor: AuditActor, peer: Option<Peer>, detail: Value) {
        let mut detail = detail;
        bound_strings(&mut detail);
        sort_keys(&mut detail);
        let mut last = self.last_ms.lock().unwrap();
        let ms = now.duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0).max(*last + 1);
        let event = AuditEvent {
            at: crate::rfc3339(UNIX_EPOCH + Duration::from_millis(ms)),
            kind: kind.into(),
            actor,
            ip: peer.map(|peer| peer.label()),
            detail,
        };
        match self.append(&event) {
            Ok(()) => *last = ms,
            Err(e) => tracing::warn!("cannot write audit event {kind}: {e:#}"),
        }
    }

    fn append(&self, event: &AuditEvent) -> anyhow::Result<()> {
        let mut line = serde_json::to_vec(event)?;
        line.push(b'\n');
        if std::fs::metadata(&self.path).is_ok_and(|m| m.is_file() && m.len() >= ROTATE_AT) {
            std::fs::rename(&self.path, &self.previous).with_context(|| format!("rotating {}", self.path.display()))?;
        }
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
            .with_context(|| format!("opening {}", self.path.display()))?;
        file.write_all(&line).with_context(|| format!("writing {}", self.path.display()))
    }

    /// Matching events from both generations, newest first. Blocking.
    pub fn read(&self, filter: &Filter) -> anyhow::Result<Vec<AuditEvent>> {
        let texts = {
            let _guard = self.last_ms.lock().unwrap();
            // Lossy: a damaged line (not UTF-8) is skipped below instead of failing the whole read.
            [&self.previous, &self.path].map(|p| match std::fs::read(p) {
                Ok(bytes) => Ok(String::from_utf8_lossy(&bytes).into_owned()),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
                Err(e) => Err(e).with_context(|| format!("reading {}", p.display())),
            })
        };
        let mut events = Vec::new();
        for text in texts {
            events.extend(text?.lines().filter_map(|l| serde_json::from_str::<AuditEvent>(l).ok()));
        }
        Ok(events
            .into_iter()
            .rev()
            .filter(|e| filter.kind.as_ref().is_none_or(|k| &e.kind == k))
            .filter(|e| filter.before.as_ref().is_none_or(|b| &e.at < b))
            .take(filter.limit)
            .collect())
    }
}

/// Cuts every string in `value` to `MAX_DETAIL_CHARS` characters.
fn bound_strings(value: &mut Value) {
    match value {
        Value::String(s) => {
            if let Some((end, _)) = s.char_indices().nth(MAX_DETAIL_CHARS) {
                s.truncate(end);
            }
        }
        Value::Array(items) => items.iter_mut().for_each(bound_strings),
        Value::Object(fields) => fields.values_mut().for_each(bound_strings),
        _ => {}
    }
}

/// Details keep their keys in alphabetical order, whatever order they were built in.
fn sort_keys(value: &mut Value) {
    match value {
        Value::Array(items) => items.iter_mut().for_each(sort_keys),
        Value::Object(fields) => {
            fields.sort_keys();
            fields.values_mut().for_each(sort_keys);
        }
        _ => {}
    }
}

/// `?limit=&before=&kind=` of `GET /api/audit` and `/api/audit.csv`.
#[derive(Deserialize)]
pub struct AuditQuery {
    limit: Option<String>,
    before: Option<String>,
    kind: Option<String>,
}

pub struct Filter {
    limit: usize,
    /// Only events strictly older than this `at`.
    before: Option<String>,
    kind: Option<String>,
}

impl Filter {
    /// Without `limit`, `default` events; any limit is capped at `max`.
    pub fn parse(q: AuditQuery, default: usize, max: usize) -> Result<Self, ApiErr> {
        let limit = match q.limit {
            None => default,
            Some(l) => match l.parse::<usize>() {
                Ok(n) if n > 0 => n.min(max),
                _ => return Err(ApiErr(StatusCode::BAD_REQUEST, "limit inválido".into())),
            },
        };
        if q.before.as_deref().is_some_and(|b| !is_rfc3339_ms(b)) {
            return Err(ApiErr(StatusCode::BAD_REQUEST, "before inválido".into()));
        }
        Ok(Self { limit, before: q.before, kind: q.kind })
    }

    /// For the JSON listing: 100 events unless asked, at most 1000.
    pub fn page(q: AuditQuery) -> Result<Self, ApiErr> {
        Self::parse(q, DEFAULT_LIMIT, MAX_LIMIT)
    }

    /// For the CSV export: everything unless asked.
    pub fn export(q: AuditQuery) -> Result<Self, ApiErr> {
        Self::parse(q, usize::MAX, usize::MAX)
    }
}

/// Whether `s` is a time as `at` writes it (`2026-01-31T23:59:59.000Z`), so comparing strings compares times.
fn is_rfc3339_ms(s: &str) -> bool {
    let b = s.as_bytes();
    let digits = |r: std::ops::Range<usize>| b[r.clone()].iter().all(u8::is_ascii_digit).then(|| s[r].parse::<u32>().unwrap());
    if b.len() != 24 || b[4] != b'-' || b[7] != b'-' || b[10] != b'T' || b[13] != b':' || b[16] != b':' || b[19] != b'.' || b[23] != b'Z' {
        return false;
    }
    matches!(
        (digits(0..4), digits(5..7), digits(8..10), digits(11..13), digits(14..16), digits(17..19), digits(20..23)),
        (Some(_), Some(1..=12), Some(1..=31), Some(0..=23), Some(0..=59), Some(0..=59), Some(_))
    )
}

/// RFC 4180 CSV with a header row and CRLF line ends; a device actor is `<id> <name>`, `detail` is its JSON.
pub fn to_csv(events: &[AuditEvent]) -> String {
    let mut out = String::from("at,kind,actor,ip,detail\r\n");
    for e in events {
        let actor = match &e.actor {
            AuditActor::Owner => "owner".to_string(),
            AuditActor::Unknown => "unknown".to_string(),
            AuditActor::Device { id, name } => format!("{id} {name}"),
        };
        let fields = [e.at.as_str(), &e.kind, &actor, e.ip.as_deref().unwrap_or(""), &e.detail.to_string()];
        out.push_str(&fields.map(csv_field).join(","));
        out.push_str("\r\n");
    }
    out
}

fn csv_field(s: &str) -> Cow<'_, str> {
    if s.contains([',', '"', '\r', '\n']) {
        Cow::Owned(format!("\"{}\"", s.replace('"', "\"\"")))
    } else {
        Cow::Borrowed(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detail_strings_are_cut_to_the_limit() {
        let long = "é".repeat(MAX_DETAIL_CHARS + 500);
        let mut detail = serde_json::json!({ "path": long, "nested": [{ "x": long }], "short": "ok", "n": 3 });
        bound_strings(&mut detail);
        let cut = "é".repeat(MAX_DETAIL_CHARS);
        assert_eq!(detail, serde_json::json!({ "path": cut, "nested": [{ "x": cut }], "short": "ok", "n": 3 }));
    }

    #[test]
    fn accepts_only_millisecond_utc_times() {
        assert!(is_rfc3339_ms("2026-11-21T08:00:00.123Z"));
        for bad in ["2026-11-21T08:00:00Z", "2026-11-21T24:00:00.000Z", "2026-00-21T08:00:00.000Z", "2026-11-21 08:00:00.000Z", "x"] {
            assert!(!is_rfc3339_ms(bad), "{bad}");
        }
    }
}
