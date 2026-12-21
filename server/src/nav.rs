//! The skill-navigator's logs: one line per navigation (`log.jsonl`) and one
//! line per skill a session opened (`read-log.jsonl`). Both are written by
//! hooks on the host and mounted at `$SKILLS_NAV_DIR` (default
//! `~/.claude/skill-nav`). Missing files read as empty — the view still works.
//!
//! `log.jsonl` has two eras: pre-2026-12-19 rows (laya ladder: `laya_ok`,
//! `stages`, `area_top`) and current rows (`ranker`, `top_score`, `ms_embed`,
//! `candidates`, `error`). Only current rows count for navigator statistics.

use std::collections::HashMap;
use std::fs;
use std::path::Path;

use serde::Deserialize;

use crate::types::{IsoTimestamp, Seconds, ShortSessionId, SkillName, TokenCount};

/// One navigation decision.
#[derive(Debug, Clone, Deserialize)]
pub struct NavRow {
    /// Local clock (`YYYY-MM-DDTHH:MM:SS`).
    pub ts: String,
    /// Session the prompt belongs to.
    #[serde(default)]
    pub session: String,
    /// Which hook fired: `prompt`, `tool:PreToolUse`, `bench`, …
    #[serde(default)]
    pub trigger: String,
    /// Prompt characters.
    #[serde(default)]
    pub context_chars: u64,
    /// `embeddings` or `bm25`.
    #[serde(default)]
    pub ranker: Option<String>,
    /// Best score (cosine or bm25).
    #[serde(default)]
    pub top_score: Option<f64>,
    /// Embedding stage milliseconds.
    #[serde(default)]
    pub ms_embed: Option<u64>,
    /// Total milliseconds.
    #[serde(default)]
    pub ms_total: Option<u64>,
    /// `(skill, score)` pairs injected; empty when below threshold.
    #[serde(default)]
    pub candidates: Vec<(String, f64)>,
    /// Embedding/fallback error, if any.
    #[serde(default)]
    pub error: Option<String>,
}

/// One skill a session opened (the deterministic read hook).
#[derive(Debug, Clone, Deserialize)]
pub struct ReadRow {
    /// Local clock.
    pub ts: String,
    /// Session.
    pub session: String,
    /// Skill opened.
    pub skill: String,
}

/// Aggregated navigator health for the dashboard.
#[derive(Debug, Clone)]
pub struct Nav {
    /// Rows counted (current era only).
    pub rows: u64,
    /// Rows that injected at least one candidate.
    pub injected: u64,
    /// Distinct sessions in the window.
    pub sessions: u64,
    /// Rows ranked by embeddings.
    pub embeddings: u64,
    /// Rows that fell back to bm25.
    pub bm25: u64,
    /// Rows with an error.
    pub errors: u64,
    /// Latency samples (ms), unsorted.
    pub latencies: Vec<u64>,
    /// Embed-latency samples (ms).
    pub embed_latencies: Vec<u64>,
    /// Top score of each row (for the threshold histogram).
    pub top_scores: Vec<f64>,
    /// Injection share by trigger kind (`prompt` / `tool`).
    pub by_trigger: Vec<(String, u64, u64)>,
    /// Uptake: injected rows where a candidate was opened within 15 min.
    pub uptake_rows: u64,
    /// Candidates injected in total.
    pub candidates: u64,
    /// Candidates opened within 15 min.
    pub candidate_hits: u64,
    /// Hits by rank (1-based) of the opened candidate.
    pub hits_by_rank: Vec<(usize, u64)>,
    /// Recent injected rows (newest last, capped).
    pub recent: Vec<NavRecent>,
    /// Read-hook rows seen.
    pub read_rows: u64,
    /// When read.
    pub generated_at: IsoTimestamp,
}

/// One injected navigation, for the recent table.
#[derive(Debug, Clone)]
pub struct NavRecent {
    /// When.
    pub ts: String,
    /// Session.
    pub session: String,
    /// Trigger.
    pub trigger: String,
    /// Ranker.
    pub ranker: String,
    /// Top score.
    pub top_score: f64,
    /// Milliseconds.
    pub ms: u64,
    /// Candidate names in rank order.
    pub candidates: Vec<String>,
    /// Candidate opened within the window (index into `candidates`), if any.
    pub hit: Option<usize>,
}

const UPTAKE_WINDOW_S: i64 = 900;

/// Seconds for a local-clock `YYYY-MM-DDTHH:MM:SS`. Both logs use the same
/// local-clock format, so treating the naive time as UTC keeps differences
/// exact without asking the OS for its zone offset.
fn local_epoch(ts: &str) -> Option<i64> {
    let f = time::macros::format_description!("[year]-[month]-[day]T[hour]:[minute]:[second]");
    time::PrimitiveDateTime::parse(ts.get(..19).unwrap_or(ts), &f)
        .ok()
        .map(|t| t.assume_utc().unix_timestamp())
}

impl Default for Nav {
    fn default() -> Self {
        Self {
            rows: 0,
            injected: 0,
            sessions: 0,
            embeddings: 0,
            bm25: 0,
            errors: 0,
            latencies: Vec::new(),
            embed_latencies: Vec::new(),
            top_scores: Vec::new(),
            by_trigger: Vec::new(),
            uptake_rows: 0,
            candidates: 0,
            candidate_hits: 0,
            hits_by_rank: Vec::new(),
            recent: Vec::new(),
            read_rows: 0,
            generated_at: IsoTimestamp::now(),
        }
    }
}

fn read_lines<T: for<'de> Deserialize<'de>>(path: &Path) -> Vec<T> {
    fs::read_to_string(path).map_or_else(
        |_| Vec::new(),
        |text| {
            text.lines()
                .filter(|l| !l.trim().is_empty())
                .filter_map(|l| serde_json::from_str::<T>(l).ok())
                .collect()
        },
    )
}

/// Load the navigator logs from `dir` and aggregate them.
#[must_use]
pub fn load(dir: Option<&Path>) -> Nav {
    let mut nav = Nav::default();
    let Some(dir) = dir else { return nav };
    let mut rows: Vec<NavRow> = read_lines(&dir.join("log.jsonl"));
    let reads: Vec<ReadRow> = read_lines(&dir.join("read-log.jsonl"));
    nav.read_rows = u64::try_from(reads.len()).unwrap_or(0);
    // Production log only: bench rows carry trigger="bench".
    rows.retain(|r| r.trigger != "bench");
    // Current era only: rows with a ranker.
    rows.retain(|r| r.ranker.is_some());
    let mut sessions = std::collections::BTreeSet::new();
    let mut by_trigger: HashMap<&'static str, (u64, u64)> = HashMap::new();
    // session -> [(epoch, skill)] from the read hook
    let mut opened: HashMap<&str, Vec<(i64, &str)>> = HashMap::new();
    for r in &reads {
        if let Some(e) = local_epoch(&r.ts) {
            opened.entry(r.session.as_str()).or_default().push((e, r.skill.as_str()));
        }
    }
    let mut hit_rank: HashMap<usize, u64> = HashMap::new();
    let cutoff = rows.len().saturating_sub(40);
    for (i, r) in rows.iter().enumerate() {
        nav.rows += 1;
        if !r.session.is_empty() {
            sessions.insert(r.session.clone());
        }
        match r.ranker.as_deref() {
            Some("embeddings") => nav.embeddings += 1,
            Some("bm25") => nav.bm25 += 1,
            _ => {}
        }
        if r.error.is_some() {
            nav.errors += 1;
        }
        if let Some(ms) = r.ms_total {
            nav.latencies.push(ms);
        }
        if let Some(ms) = r.ms_embed {
            nav.embed_latencies.push(ms);
        }
        if let Some(s) = r.top_score {
            nav.top_scores.push(s);
        }
        let kind = if r.trigger.starts_with("tool") { "tool" } else { "prompt" };
        let e = by_trigger.entry(if kind == "tool" { "tool" } else { "prompt" }).or_default();
        e.1 += 1;
        if r.candidates.is_empty() {
            continue;
        }
        nav.injected += 1;
        e.0 += 1;
        nav.candidates += u64::try_from(r.candidates.len()).unwrap_or(0);
        // Uptake: an injected candidate opened in the same session within 15 min.
        let t0 = local_epoch(&r.ts);
        let mut hit: Option<usize> = None;
        if let Some(t0) = t0 {
            let names: Vec<&(i64, &str)> = opened
                .get(r.session.as_str())
                .map_or_else(Vec::new, |v| {
                    v.iter()
                        .filter(|(t, _)| *t >= t0 && *t <= t0 + UPTAKE_WINDOW_S)
                        .collect()
                });
            for (idx, (name, _)) in r.candidates.iter().enumerate() {
                if names.iter().any(|(_, n)| *n == name.as_str()) {
                    *hit_rank.entry(idx + 1).or_default() += 1;
                    nav.candidate_hits += 1;
                    if hit.is_none() {
                        hit = Some(idx);
                    }
                }
            }
            if hit.is_some() {
                nav.uptake_rows += 1;
            }
        }
        if i >= cutoff {
            nav.recent.push(NavRecent {
                ts: r.ts.clone(),
                session: r.session.clone(),
                trigger: r.trigger.clone(),
                ranker: r.ranker.clone().unwrap_or_default(),
                top_score: r.top_score.unwrap_or(0.0),
                ms: r.ms_total.unwrap_or(0),
                candidates: r.candidates.iter().map(|(n, _)| n.clone()).collect(),
                hit,
            });
        }
    }
    nav.sessions = u64::try_from(sessions.len()).unwrap_or(0);
    nav.by_trigger = ["prompt", "tool"]
        .into_iter()
        .filter_map(|k| by_trigger.get(k).map(|(i, t)| (k.to_owned(), *i, *t)))
        .collect();
    let mut hr: Vec<(usize, u64)> = hit_rank.into_iter().collect();
    hr.sort_unstable_by_key(|(r, _)| *r);
    nav.hits_by_rank = hr;
    nav.recent.truncate(40);
    nav
}

/// Median of unsorted samples.
#[must_use]
pub fn median(v: &[u64]) -> u64 {
    if v.is_empty() {
        return 0;
    }
    let mut s = v.to_vec();
    s.sort_unstable();
    s.get(s.len() / 2).copied().unwrap_or(0)
}

/// 95th percentile of unsorted samples.
#[must_use]
pub fn p95(v: &[u64]) -> u64 {
    if v.is_empty() {
        return 0;
    }
    let mut s = v.to_vec();
    s.sort_unstable();
    s.get((s.len() * 95) / 100).copied().unwrap_or(0)
}

/// Share as a whole percentage (0 when the denominator is zero).
#[must_use]
pub fn pct(num: u64, den: u64) -> u64 {
    if den == 0 { 0 } else { (num * 100).div_ceil(den) }
}

// Unused imports kept off the surface: the view shows names, not typed ids.
const _: Option<(SkillName, ShortSessionId, Seconds, TokenCount)> = None;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aggregates_the_current_era_and_joins_uptake() {
        let dir = std::env::temp_dir().join(format!("sv-nav-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let _ = fs::write(
            dir.join("log.jsonl"),
            concat!(
                r#"{"ts":"2026-12-20T10:00:00","session":"aaaa1111","trigger":"prompt","ranker":"embeddings","top_score":0.7,"ms_embed":120,"ms_total":150,"candidates":[["gradr-infra",0.7],["push",0.6]],"error":null}"#, "\n",
                r#"{"ts":"2026-12-20T10:01:00","session":"bbbb2222","trigger":"prompt","ranker":"embeddings","top_score":0.4,"ms_total":200,"candidates":[],"error":null}"#, "\n",
                r#"{"ts":"2026-12-20T10:02:00","session":"cccc3333","trigger":"prompt","ranker":"bm25","top_score":20,"ms_total":5,"candidates":[["machines",20]],"error":"embeddings: TimeoutError"}"#, "\n",
                r#"{"ts":"2026-12-20T10:03:00","session":"dddd4444","trigger":"bench","ranker":"embeddings","top_score":0.9,"ms_total":50,"candidates":[["x",0.9]],"error":null}"#, "\n",
                r#"{"ts":"2026-12-20T09:00:00","session":"old00000","laya_ok":false,"error":"disabled"}"#, "\n",
            ),
        );
        let _ = fs::write(
            dir.join("read-log.jsonl"),
            r#"{"ts":"2026-12-20T10:05:00","session":"aaaa1111","skill":"push"}"#,
        );
        let n = load(Some(&dir));
        assert_eq!(n.rows, 3, "bench and pre-ranker rows excluded");
        assert_eq!(n.injected, 2);
        assert_eq!(n.embeddings, 2);
        assert_eq!(n.bm25, 1);
        assert_eq!(n.errors, 1);
        assert_eq!(n.sessions, 3);
        assert_eq!(n.candidate_hits, 1, "push opened in aaaa1111 within 15 min");
        assert_eq!(n.uptake_rows, 1);
        assert_eq!(n.hits_by_rank, vec![(2, 1)]);
        assert_eq!(n.read_rows, 1);
        assert_eq!(median(&[300, 100, 200]), 200);
        assert_eq!(p95(&[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20]), 20);
        assert_eq!(pct(1, 3), 34);
        assert_eq!(pct(0, 0), 0);
        let _ = fs::remove_dir_all(&dir);
    }
}
