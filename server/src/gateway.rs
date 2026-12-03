//! Optional: real context growth from a claude-code-router request log
//! (`request-logs.sqlite`). Each row is one model call; `input_tokens` is the
//! context the model actually saw. Rows are matched to a session by the
//! `x-claude-code-session-id` request header.

use std::path::Path;

use rusqlite::{Connection, OpenFlags};
use time::format_description::well_known::Rfc3339;
use time::macros::format_description;
use time::{Duration, OffsetDateTime};

use crate::api::GrowthPoint;
use crate::types::{ModelId, Seconds, ShortSessionId, TokenCount};

fn session_header(raw: Option<&str>) -> String {
    let Some(v) = raw.and_then(|r| serde_json::from_str::<serde_json::Value>(r).ok()) else {
        return String::new();
    };
    v.as_object()
        .and_then(|h| {
            h.iter()
                .find(|(k, _)| k.eq_ignore_ascii_case("x-claude-code-session-id"))
        })
        .and_then(|(_, v)| v.as_str())
        .unwrap_or_default()
        .to_owned()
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
    output: Option<i64>,
}

fn rows(db: &Path, from: &str, to: &str) -> rusqlite::Result<Vec<Row>> {
    let conn = Connection::open_with_flags(
        db,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    let mut st = conn.prepare(
        "SELECT created_at, request_headers, model, input_tokens, output_tokens FROM request_logs \
         WHERE created_at >= ?1 AND created_at <= ?2 ORDER BY created_at",
    )?;
    st.query_map([from, to], |r| {
        Ok(Row {
            created_at: r.get(0)?,
            headers: r.get(1)?,
            model: r.get(2)?,
            input: r.get(3)?,
            output: r.get(4)?,
        })
    })?
    .collect()
}

/// Gateway rows for this session within 48h of its start. Empty when no log
/// is configured or it cannot be read.
#[must_use]
pub fn growth(db: Option<&Path>, id: &ShortSessionId, start: OffsetDateTime) -> Vec<GrowthPoint> {
    let Some(db) = db else { return Vec::new() };
    let from = bound(start - Duration::seconds(15));
    let to = bound(start + Duration::hours(48));
    rows(db, &from, &to)
        .unwrap_or_default()
        .into_iter()
        .filter(|r| session_header(r.headers.as_deref()).starts_with(id.as_str()))
        .filter_map(|r| {
            Some(GrowthPoint {
                dt: Seconds::between(start, utc(&r.created_at)?),
                input: tokens(r.input),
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
            "CREATE TABLE request_logs (created_at TEXT, request_headers TEXT, model TEXT, input_tokens INT, output_tokens INT);
             INSERT INTO request_logs VALUES ('2026-12-01T10:00:05', '{\"X-Claude-Code-Session-Id\":\"abcdef12-xyz\"}', 'm', 1000, 10);
             INSERT INTO request_logs VALUES ('2026-12-01T10:01:00.000Z', '{\"x-claude-code-session-id\":\"abcdef12-xyz\"}', 'm', 2500, 20);
             INSERT INTO request_logs VALUES ('2026-12-01T10:00:30', '{\"x-claude-code-session-id\":\"99999999-other\"}', 'm', 9, 9);
             INSERT INTO request_logs VALUES ('2026-12-01T10:00:40', NULL, 'leg', 7, 7);",
        )?;
        drop(c);
        let id = ShortSessionId::parse("abcdef12").map_err(|_| rusqlite::Error::InvalidQuery)?;
        let start = utc("2026-12-01T10:00:00Z").ok_or(rusqlite::Error::InvalidQuery)?;
        let g: Vec<(u64, u64)> = growth(Some(&db), &id, start)
            .iter()
            .map(|p| (p.dt.get(), p.input.get()))
            .collect();
        assert_eq!(g, vec![(5, 1000), (60, 2500)]);
        assert!(growth(None, &id, start).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
        Ok(())
    }
}
