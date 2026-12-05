//! Optional: real context growth from a claude-code-router request log
//! (`request-logs.sqlite`). Each row is one model call. `input_tokens` is ONLY
//! the uncached slice — a mid-session turn can log 300 there while sending 60k
//! of context, the rest sitting in `cache_read_tokens` / `cache_write_tokens`.
//! The context the model saw is `input + cache_read + cache_write`; plotting
//! `input_tokens` alone makes every cached session read as noise. Rows are
//! matched to a session by the `x-claude-code-session-id` request header
//! (router upstream legs carry no session id and are excluded by that).

use std::path::Path;

use rusqlite::{Connection, OpenFlags};
use time::format_description::well_known::Rfc3339;
use time::macros::format_description;
use time::{Duration, OffsetDateTime};

use crate::api::GrowthPoint;
use crate::session::Leg;
use crate::types::{ModelId, Seconds, ShortSessionId, TokenCount};

/// The client's session header: set by Claude Code on the request the router
/// receives.
const CLIENT_SESSION: &str = "x-claude-code-session-id";
/// The Auto Discount router's own header on the upstream legs it sends.
const LEG_SESSION: &str = "x-auto-session";

fn header(raw: Option<&str>, keys: &[&str]) -> String {
    let Some(v) = raw.and_then(|r| serde_json::from_str::<serde_json::Value>(r).ok()) else {
        return String::new();
    };
    v.as_object()
        .and_then(|h| {
            h.iter()
                .find(|(k, _)| keys.iter().any(|want| k.eq_ignore_ascii_case(want)))
        })
        .and_then(|(_, v)| v.as_str())
        .unwrap_or_default()
        .to_owned()
}

fn session_header(raw: Option<&str>) -> String {
    header(raw, &[CLIENT_SESSION])
}

/// The log stores UTC, sometimes without a zone suffix.
fn utc(s: &str) -> Option<OffsetDateTime> {
    OffsetDateTime::parse(s, &Rfc3339)
        .ok()
        .or_else(|| OffsetDateTime::parse(&format!("{s}Z"), &Rfc3339).ok())
}

fn bound(t: OffsetDateTime) -> String {
    t.format(format_description!(
        "[year]-[month]-[day]T[hour]:[minute]:[second]"
    ))
    .unwrap_or_default()
}

fn tokens(n: Option<i64>) -> TokenCount {
    TokenCount::new(n.and_then(|v| u64::try_from(v).ok()).unwrap_or(0))
}

struct Row {
    created_at: String,
    headers: Option<String>,
    model: Option<String>,
    input: Option<i64>,
    cache_read: Option<i64>,
    cache_write: Option<i64>,
    output: Option<i64>,
}

fn rows(db: &Path, from: &str, to: &str) -> rusqlite::Result<Vec<Row>> {
    let conn = Connection::open_with_flags(
        db,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    let mut st = conn.prepare(
        "SELECT created_at, request_headers, model, input_tokens, cache_read_tokens, \
         cache_write_tokens, output_tokens FROM request_logs \
         WHERE created_at >= ?1 AND created_at <= ?2 ORDER BY created_at",
    )?;
    st.query_map([from, to], |r| {
        Ok(Row {
            created_at: r.get(0)?,
            headers: r.get(1)?,
            model: r.get(2)?,
            input: r.get(3)?,
            cache_read: r.get(4)?,
            cache_write: r.get(5)?,
            output: r.get(6)?,
        })
    })?
    .collect()
}

/// Upstream calls carrying this session's id between `from` and `to`, for
/// [`crate::session::route`]. Filtering by id happens in SQL so a long
/// session does not pull every other client's rows through memory. Empty when
/// no log is configured or it cannot be read.
#[must_use]
pub fn legs(
    db: Option<&Path>,
    id: &ShortSessionId,
    from: OffsetDateTime,
    to: OffsetDateTime,
) -> Vec<Leg> {
    legs_many(db, &[(id.clone(), from, to)])
        .remove(id)
        .unwrap_or_default()
}

/// Legs for many sessions in one pass over the log: one indexed range scan
/// over the union of their windows, grouped by session id in Rust. A
/// per-session `instr` scan costs seconds for a session spanning weeks; this
/// keeps a cold summary list to one scan. Sessions with no rows are absent.
#[must_use]
pub fn legs_many(
    db: Option<&Path>,
    wants: &[(ShortSessionId, OffsetDateTime, OffsetDateTime)],
) -> std::collections::HashMap<ShortSessionId, Vec<Leg>> {
    let mut out = std::collections::HashMap::new();
    let (Some(db), Some(from), Some(to)) = (
        db,
        wants.iter().map(|w| w.1).min(),
        wants.iter().map(|w| w.2).max(),
    ) else {
        return out;
    };
    let window: std::collections::HashMap<&str, (OffsetDateTime, OffsetDateTime)> = wants
        .iter()
        .map(|(id, f, t)| {
            (
                id.as_str(),
                (*f - Duration::minutes(1), *t + Duration::minutes(5)),
            )
        })
        .collect();
    // Extract the session header in SQLite (C JSON parser, no row leaves the
    // database unless it belongs to a wanted session): ~5× faster than
    // parsing every header in Rust over a months-wide window.
    let read = || -> rusqlite::Result<Vec<(String, String, Leg)>> {
        let conn = Connection::open_with_flags(
            db,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        let marks = vec!["?"; window.len()].join(",");
        let sql = format!(
            "SELECT sid, created_at, model, input_tokens, cache_read_tokens, cache_write_tokens FROM ( \
               SELECT substr(coalesce(json_extract(request_headers, '$.\"{LEG_SESSION}\"'), \
                                      json_extract(request_headers, '$.\"{CLIENT_SESSION}\"'), \
                                      json_extract(request_headers, '$.\"X-Auto-Session\"'), \
                                      json_extract(request_headers, '$.\"X-Claude-Code-Session-Id\"')), 1, 8) AS sid, \
                      created_at, model, input_tokens, cache_read_tokens, cache_write_tokens \
               FROM request_logs WHERE created_at >= ? AND created_at <= ? AND json_valid(request_headers) \
             ) WHERE sid IN ({marks})"
        );
        let mut st = conn.prepare(&sql)?;
        let lo = bound(from - Duration::minutes(1));
        let hi = bound(to + Duration::minutes(5));
        let params: Vec<&str> = [lo.as_str(), hi.as_str()]
            .into_iter()
            .chain(window.keys().copied())
            .collect();
        st.query_map(rusqlite::params_from_iter(params), |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, Option<String>>(2)?,
                r.get::<_, Option<i64>>(3)?,
                r.get::<_, Option<i64>>(4)?,
                r.get::<_, Option<i64>>(5)?,
            ))
        })?
        .flatten()
        .filter_map(|(sid, at, model, input, read, write)| {
            Some((
                sid,
                at,
                Leg {
                    model: ModelId::parse(model?).ok()?,
                    input: tokens(input),
                    cache_read: tokens(read),
                    cache_write: tokens(write),
                },
            ))
        })
        .map(Ok)
        .collect()
    };
    for (sid, at, leg) in read().unwrap_or_default() {
        let Some((f, t)) = window.get(sid.as_str()) else {
            continue;
        };
        if !utc(&at).is_some_and(|at| at >= *f && at <= *t) {
            continue;
        }
        let Ok(id) = ShortSessionId::parse(sid) else {
            continue;
        };
        out.entry(id).or_insert_with(Vec::new).push(leg);
    }
    out
}

/// Gateway rows for this session, from its start to `last_dt` after it (a
/// session whose events span days needs the window extended to its last
/// event, capped at a week so dead sessions stay cheap). Empty when no log is
/// configured or it cannot be read.
#[must_use]
pub fn growth(
    db: Option<&Path>,
    id: &ShortSessionId,
    start: OffsetDateTime,
    last_dt: Seconds,
) -> Vec<GrowthPoint> {
    let Some(db) = db else { return Vec::new() };
    let hours = i64::try_from(last_dt.get() / 3600 + 1)
        .unwrap_or(48)
        .max(48);
    let window = Duration::hours(hours.min(24 * 7));
    let from = bound(start - Duration::seconds(15));
    let to = bound(start + window);
    rows(db, &from, &to)
        .unwrap_or_default()
        .into_iter()
        .filter(|r| session_header(r.headers.as_deref()).starts_with(id.as_str()))
        .filter_map(|r| {
            let input =
                tokens(r.input).get() + tokens(r.cache_read).get() + tokens(r.cache_write).get();
            Some(GrowthPoint {
                dt: Seconds::between(start, utc(&r.created_at)?),
                input: TokenCount::new(input),
                output: tokens(r.output),
                model: ModelId::parse(r.model.unwrap_or_default()).ok()?,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_this_sessions_calls() -> rusqlite::Result<()> {
        let dir = std::env::temp_dir().join(format!("sv-gw-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let db = dir.join("request-logs.sqlite");
        let _ = std::fs::remove_file(&db);
        let c = Connection::open(&db)?;
        c.execute_batch(
            "CREATE TABLE request_logs (created_at TEXT, request_headers TEXT, model TEXT, \
             input_tokens INT, cache_read_tokens INT, cache_write_tokens INT, output_tokens INT);
             INSERT INTO request_logs VALUES ('2026-12-01T10:00:05', '{\"X-Claude-Code-Session-Id\":\"abcdef12-xyz\"}', 'm', 1000, 0, 0, 10);
             INSERT INTO request_logs VALUES ('2026-12-01T10:01:00.000Z', '{\"x-claude-code-session-id\":\"abcdef12-xyz\"}', 'm', 300, 40000, 0, 20);
             INSERT INTO request_logs VALUES ('2026-12-01T10:00:30', '{\"x-claude-code-session-id\":\"99999999-other\"}', 'm', 9, 0, 0, 9);
             INSERT INTO request_logs VALUES ('2026-12-01T10:00:40', NULL, 'leg', 7, 7, 0, 7);
             INSERT INTO request_logs VALUES ('2026-12-01T10:01:00.100Z', '{\"x-auto-session\":\"abcdef12-xyz\"}', 'up/glm', 300, 40000, 0, 20);",
        )?;
        drop(c);
        let id = ShortSessionId::parse("abcdef12").map_err(|_| rusqlite::Error::InvalidQuery)?;
        let start = utc("2026-12-01T10:00:00Z").ok_or(rusqlite::Error::InvalidQuery)?;
        let g: Vec<(u64, u64)> = growth(Some(&db), &id, start, Seconds::new(0))
            .iter()
            .map(|p| (p.dt.get(), p.input.get()))
            .collect();
        // The cached call's real context is 40,300, not the 300 uncached slice.
        assert_eq!(g, vec![(5, 1000), (60, 40_300)]);
        assert!(growth(None, &id, start, Seconds::new(0)).is_empty());
        // Legs include the router's upstream row, found by its own header.
        let end = utc("2026-12-01T10:01:00Z").ok_or(rusqlite::Error::InvalidQuery)?;
        let mut models: Vec<String> = legs(Some(&db), &id, start, end)
            .into_iter()
            .map(|l| l.model.as_str().to_owned())
            .collect();
        models.sort();
        assert_eq!(models, vec!["m", "m", "up/glm"]);
        let _ = std::fs::remove_dir_all(&dir);
        Ok(())
    }

    #[test]
    fn window_extends_to_the_last_event_but_caps_at_a_week()
    -> Result<(), Box<dyn std::error::Error>> {
        let dir = std::env::temp_dir().join(format!("sv-gw-w-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let db = dir.join("request-logs.sqlite");
        let _ = std::fs::remove_file(&db);
        let c = Connection::open(&db).map_err(|_| rusqlite::Error::InvalidQuery)?;
        c.execute_batch(
            "CREATE TABLE request_logs (created_at TEXT, request_headers TEXT, model TEXT, \
             input_tokens INT, cache_read_tokens INT, cache_write_tokens INT, output_tokens INT);
             INSERT INTO request_logs VALUES ('2026-12-01T10:00:05', '{\"x-claude-code-session-id\":\"abcdef12-xyz\"}', 'm', 1000, 0, 0, 10);
             INSERT INTO request_logs VALUES ('2026-12-03T13:00:05', '{\"x-claude-code-session-id\":\"abcdef12-xyz\"}', 'm', 2000, 0, 0, 10);
             INSERT INTO request_logs VALUES ('2026-12-09T10:00:05', '{\"x-claude-code-session-id\":\"abcdef12-xyz\"}', 'm', 3000, 0, 0, 10);",
        )?;
        drop(c);
        let id = ShortSessionId::parse("abcdef12").map_err(|_| rusqlite::Error::InvalidQuery)?;
        let start = utc("2026-12-01T10:00:00Z").ok_or(rusqlite::Error::InvalidQuery)?;
        // Default 48h floor: only the first call.
        assert_eq!(growth(Some(&db), &id, start, Seconds::new(0)).len(), 1);
        // Events span 51h: the window extends past 48h to cover the second call.
        assert_eq!(
            growth(Some(&db), &id, start, Seconds::new(51 * 3600)).len(),
            2
        );
        // Events span 8 days: the 7d cap keeps the day-8 call out.
        assert_eq!(
            growth(Some(&db), &id, start, Seconds::new(8 * 86_400)).len(),
            2
        );
        let _ = std::fs::remove_dir_all(&dir);
        Ok(())
    }
}
