//! Traces: real skill paths rebuilt from Claude Code transcripts
//! (`<projects>/<project>/<session>.jsonl`, subagents under `<session>/subagents/`).
//! Only what the transcript proves: Skill tool calls and Reads of files in the
//! skills repo, in order. No inferred reasons or outcomes.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Seek as _};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::SystemTime;

use regex::Regex;
use serde_json::Value;

use crate::api::{
    CallKind, LedgerCall, LedgerTurn, SkillWeight, SubMeta, Trace, TraceDetail, TraceEvent, Traces,
};
use crate::catalog;
use crate::config::Config;
use crate::gateway;
use crate::repo;
use crate::types::{
    FileName, HostName, IsoTimestamp, ModelId, RelPath, Seconds, ShortSessionId, SkillName,
    TokenCount, UseCount,
};

/// Newest transcripts scanned for `/api/traces`.
const SCAN_FILES: usize = 600;

/// ~1k tok for a typical screenshot, flat.
const IMG_EST: u64 = 1_400;

/// Huge transcripts: ledger the tail only.
pub const LEDGER_MAX_BYTES: u64 = 80_000_000;

/// Huge transcripts are skipped in the startup warm and in summary listings
/// (they stay reachable by direct id).
fn too_big_for_warm(f: &Path) -> bool {
    fs::metadata(f).is_ok_and(|m| m.len() > LEDGER_MAX_BYTES)
}

/// Where a tool call's result lives in its input, best-effort.
const TARGET_KEYS: [&str; 7] = [
    "file_path",
    "notebook_path",
    "path",
    "url",
    "pattern",
    "command",
    "query",
];

fn target_of(tool: &str, input: Option<&Value>) -> String {
    let at = |k: &str| {
        input
            .and_then(|i| i.get(k))
            .and_then(Value::as_str)
            .filter(|v| !v.is_empty())
            .map(str::to_owned)
    };
    for k in TARGET_KEYS {
        if let Some(v) = at(k) {
            return v.chars().take(140).collect();
        }
    }
    if tool == "Task" || tool == "Agent" {
        let d = input
            .and_then(|i| i.get("description"))
            .and_then(Value::as_str)
            .unwrap_or_default();
        return d.chars().take(100).collect();
    }
    if let Some(skill) = at("skill").or_else(|| at("command")) {
        return skill.chars().take(140).collect();
    }
    String::new()
}

/// One raw tool call before its result is attached.
#[derive(Debug, Clone)]
struct RawCall {
    id: String,
    tool: String,
    kind: CallKind,
    target: String,
    est_in: u64,
    err: bool,
}

/// One assistant turn.
#[derive(Debug, Clone)]
pub struct RawTurn {
    ts: Option<IsoTimestamp>,
    dt: Seconds,
    gen_out: TokenCount,
    calls: Vec<RawCall>,
}

#[derive(Debug, Default)]
struct RawLedger {
    first: Option<IsoTimestamp>,
    task: String,
    model: String,
    turns: Vec<RawTurn>,
    truncated: bool,
    orphan_results: u64,
    /// Skill references actually read (`skill` → files), from `Read` calls.
    refs_read: BTreeMap<String, BTreeSet<String>>,
}

/// Estimated result size of a `tool_result` block (text chars ÷ 4, images flat).
fn result_est(content: Option<&Value>) -> u64 {
    match content {
        Some(Value::String(s)) => {
            TokenCount::from_chars(u64::try_from(s.chars().count()).unwrap_or(u64::MAX)).get()
        }
        Some(Value::Array(parts)) => parts
            .iter()
            .map(|x| match x.get("type").and_then(Value::as_str) {
                Some("text") => TokenCount::from_chars(
                    u64::try_from(
                        x.get("text")
                            .and_then(Value::as_str)
                            .unwrap_or_default()
                            .chars()
                            .count(),
                    )
                    .unwrap_or(u64::MAX),
                )
                .get(),
                Some("image") => IMG_EST,
                _ => 0,
            })
            .sum(),
        _ => 0,
    }
}

fn skill_ref_file(fp: &str, names: &Names) -> Option<(SkillName, String)> {
    let (node, rel) = skill_path(fp, names)?;
    if rel == "SKILL.md" || rel.is_empty() {
        return None;
    }
    Some((
        node,
        rel.strip_prefix("references/").unwrap_or(&rel).to_owned(),
    ))
}

/// One pass over a transcript: every assistant turn with its tool calls, each
/// call's result size, and which skill references were actually read. On a
/// main transcript the subagents' lines (`isSidechain`) are skipped — they
/// live in their own files; on a subagent's own file they are the content.
#[allow(clippy::too_many_lines)]
fn scan_ledger_lines(f: &Path, names: &Names, main: bool) -> RawLedger {
    let mut led = RawLedger::default();
    let Ok(file) = File::open(f) else {
        return led;
    };
    let full = file.metadata().map_or(0, |m| m.len());
    let mut reader = BufReader::new(file);
    if full > LEDGER_MAX_BYTES {
        // Tail only, starting at the next line boundary.
        let skip = full - LEDGER_MAX_BYTES;
        if reader.seek(std::io::SeekFrom::Start(skip)).is_err() {
            return led;
        }
        let mut drift = Vec::new();
        let _ = reader.read_until(b'\n', &mut drift);
        led.truncated = true;
    }
    let mut errored: HashSet<String> = HashSet::new();
    let mut results: HashMap<String, u64> = HashMap::new();
    let mut buf = Vec::new();
    loop {
        buf.clear();
        match reader.read_until(b'\n', &mut buf) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        let Ok(o) = serde_json::from_slice::<Value>(&buf) else {
            continue;
        };
        let ts = o
            .get("timestamp")
            .and_then(Value::as_str)
            .and_then(|t| IsoTimestamp::parse(t).ok());
        if led.first.is_none() {
            led.first.clone_from(&ts);
        }
        if main && o.get("isSidechain").and_then(Value::as_bool) == Some(true) {
            continue;
        }
        let typ = o.get("type").and_then(Value::as_str);
        let message = o.get("message");
        let content = message.and_then(|m| m.get("content"));
        if typ == Some("assistant") {
            if led.model.is_empty()
                && let Some(m) = message.and_then(|m| m.get("model")).and_then(Value::as_str)
            {
                m.clone_into(&mut led.model);
            }
            let mut calls = Vec::new();
            let mut gen_out = 0;
            for c in content.and_then(Value::as_array).into_iter().flatten() {
                let Some(dict) = c.as_object() else { continue };
                match dict.get("type").and_then(Value::as_str) {
                    Some("text" | "thinking") => {
                        let text = dict
                            .get("text")
                            .or_else(|| dict.get("thinking"))
                            .and_then(Value::as_str)
                            .unwrap_or_default();
                        gen_out += TokenCount::from_chars(
                            u64::try_from(text.chars().count()).unwrap_or(u64::MAX),
                        )
                        .get();
                    }
                    Some("tool_use") => {
                        let tool = dict.get("name").and_then(Value::as_str).unwrap_or("?");
                        let input = dict.get("input");
                        let target = target_of(tool, input);
                        // Reads under the skills repo mark those refs as read.
                        if tool == "Read"
                            && let Some(fp) = input
                                .and_then(|i| i.get("file_path"))
                                .and_then(Value::as_str)
                            && let Some((node, rel)) = skill_ref_file(fp, names)
                        {
                            led.refs_read
                                .entry(node.as_str().to_owned())
                                .or_default()
                                .insert(rel);
                        }
                        calls.push(RawCall {
                            id: dict
                                .get("id")
                                .and_then(Value::as_str)
                                .unwrap_or_default()
                                .to_owned(),
                            tool: tool.to_owned(),
                            kind: CallKind::parse(tool),
                            target,
                            est_in: 0,
                            err: false,
                        });
                    }
                    _ => {}
                }
            }
            if !calls.is_empty() || gen_out > 0 {
                led.turns.push(RawTurn {
                    ts,
                    dt: Seconds::ZERO,
                    gen_out: TokenCount::new(gen_out),
                    calls,
                });
            }
        } else if typ == Some("user") {
            if let Some(Value::Array(parts)) = content {
                for c in parts {
                    let Some(dict) = c.as_object() else { continue };
                    if dict.get("type").and_then(Value::as_str) != Some("tool_result") {
                        continue;
                    }
                    let id = dict
                        .get("tool_use_id")
                        .and_then(Value::as_str)
                        .unwrap_or_default();
                    results.insert(id.to_owned(), result_est(dict.get("content")));
                    if dict.get("is_error").and_then(Value::as_bool) == Some(true) {
                        errored.insert(id.to_owned());
                    }
                }
            }
            if led.task.is_empty() && o.get("isMeta").and_then(Value::as_bool) != Some(true) {
                let t = user_text(o.get("message").and_then(|m| m.get("content")));
                if !t.is_empty() {
                    led.task = t;
                }
            }
        }
    }
    // Attach each call's result by id; a call with no result is an orphan
    // (it scrolled out of a truncated tail, or the session is still running).
    for turn in &mut led.turns {
        for call in &mut turn.calls {
            if let Some(est) = results.remove(&call.id) {
                call.est_in = est;
                call.err = errored.contains(&call.id);
            } else {
                led.orphan_results += 1;
            }
        }
    }
    led
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    Invoke,
    Read,
    Ref,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct RawEvent {
    ts: Option<IsoTimestamp>,
    step: Step,
    node: SkillName,
    /// `SKILL.md` for reads, path inside the skill for refs, empty for invokes.
    file: String,
    sub: bool,
}

#[derive(Debug, Default)]
struct Scan {
    events: Vec<RawEvent>,
    task: String,
    model: String,
    first: Option<IsoTimestamp>,
}

/// Skill names in the repo, keyed by their plain string (transcripts give plain strings).
type Names = HashMap<String, SkillName>;

/// Bounded LRU cache: entries in least-recently-used order, oldest evicted
/// beyond `cap`. Keyed on path; rebuilt when the (mtime, size) key changes.
type CacheEntry<T> = (PathBuf, (SystemTime, u64), T);

#[derive(Debug)]
struct Cached<T> {
    cap: usize,
    entries: Mutex<Vec<CacheEntry<T>>>,
}

impl<T> Cached<T> {
    fn new(cap: usize) -> Self {
        Self {
            cap,
            entries: Mutex::new(Vec::new()),
        }
    }
}

const SCAN_CAP: usize = 400;
const LEDGER_CAP: usize = 200;

/// Parsed transcripts, keyed by path and invalidated by mtime + size.
#[derive(Debug)]
pub struct Cache {
    scans: Cached<Arc<Scan>>,
    ledgers: Cached<Arc<RawLedger>>,
}

impl Default for Cache {
    fn default() -> Self {
        Self {
            scans: Cached::new(SCAN_CAP),
            ledgers: Cached::new(LEDGER_CAP),
        }
    }
}

static TS: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r#""timestamp":"([^"]+)""#).ok());
const NO_PROMPT: &str = "(no prompt text)";

fn user_text(content: Option<&Value>) -> String {
    let text = match content {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(parts)) => parts
            .iter()
            .filter(|p| p.get("type").and_then(Value::as_str) == Some("text"))
            .filter_map(|p| p.get("text").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join(" "),
        _ => String::new(),
    };
    let t = text.trim();
    let head: String = t.chars().take(40).collect();
    if t.is_empty() || t.starts_with('<') || head.contains("tool_result") {
        return String::new();
    }
    t.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(160)
        .collect()
}

/// `…/.claude/skills/[library/<domain>/]<skill>/<rest>` → (skill, rest).
fn skill_path(fp: &str, names: &Names) -> Option<(SkillName, String)> {
    const MARKER: &str = "/.claude/skills/";
    let at = fp.find(MARKER)?;
    let mut parts: Vec<&str> = fp.get(at + MARKER.len()..)?.split('/').collect();
    if parts.first() == Some(&"library") && parts.len() >= 3 {
        parts.drain(..2);
    }
    let name = names.get(*parts.first()?)?.clone();
    let rest = parts.get(1..).unwrap_or_default().join("/");
    Some((
        name,
        if rest.is_empty() {
            "SKILL.md".to_owned()
        } else {
            rest
        },
    ))
}

fn tool_events(
    content: &Value,
    ts: Option<&IsoTimestamp>,
    names: &Names,
    sub: bool,
    out: &mut Vec<RawEvent>,
) {
    for c in content.as_array().into_iter().flatten() {
        if c.get("type").and_then(Value::as_str) != Some("tool_use") {
            continue;
        }
        let input = c.get("input");
        let field = |k: &str| input.and_then(|i| i.get(k));
        let ev = |step, node, file| RawEvent {
            ts: ts.cloned(),
            step,
            node,
            file,
            sub,
        };
        match c.get("name").and_then(Value::as_str) {
            Some("Skill") => {
                let v = field("skill")
                    .filter(|v| !v.is_null())
                    .or_else(|| field("command"));
                let s = v
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .trim_start_matches('/');
                if let Some(node) = names.get(s) {
                    out.push(ev(Step::Invoke, node.clone(), String::new()));
                }
            }
            Some("Read") => {
                let fp = field("file_path")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                if let Some((node, rel)) = skill_path(fp, names) {
                    if rel == "SKILL.md" {
                        out.push(ev(Step::Read, node, rel));
                    } else {
                        let file = rel.strip_prefix("references/").unwrap_or(&rel).to_owned();
                        out.push(ev(Step::Ref, node, file));
                    }
                }
            }
            _ => {}
        }
    }
}

fn scan_lines(f: &Path, names: &Names, sub: bool) -> Scan {
    let mut scan = Scan::default();
    let Ok(file) = File::open(f) else { return scan };
    // Stream: transcripts can be hundreds of MB.
    let mut reader = BufReader::new(file);
    let mut buf = Vec::new();
    loop {
        buf.clear();
        match reader.read_until(b'\n', &mut buf) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        let raw = String::from_utf8_lossy(&buf);
        let raw = raw.trim_end_matches(['\n', '\r']);
        if scan.first.is_none() {
            scan.first = TS
                .as_ref()
                .and_then(|re| re.captures(raw))
                .and_then(|c| c.get(1))
                .and_then(|m| IsoTimestamp::parse(m.as_str()).ok());
        }
        let want_task = scan.task.is_empty() && raw.contains(r#""type":"user""#);
        let want_tool = raw.contains(r#""tool_use""#)
            && (raw.contains(r#""Skill""#) || raw.contains("/.claude/skills/"));
        if !want_task && !want_tool {
            continue;
        }
        let Ok(o) = serde_json::from_str::<Value>(raw) else {
            continue;
        };
        let kind = o.get("type").and_then(Value::as_str);
        let message = o.get("message");
        let content = message.and_then(|m| m.get("content"));
        if want_task
            && kind == Some("user")
            && o.get("isMeta").and_then(Value::as_bool) != Some(true)
        {
            scan.task = user_text(content);
        }
        if !want_tool || kind != Some("assistant") {
            continue;
        }
        if scan.model.is_empty() {
            message
                .and_then(|m| m.get("model"))
                .and_then(Value::as_str)
                .unwrap_or_default()
                .clone_into(&mut scan.model);
        }
        let ts = o
            .get("timestamp")
            .and_then(Value::as_str)
            .and_then(|t| IsoTimestamp::parse(t).ok());
        if let Some(c) = content {
            tool_events(c, ts.as_ref(), names, sub, &mut scan.events);
        }
    }
    scan
}

impl Cache {
    fn cached<T: Clone>(
        map: &Cached<T>,
        f: &Path,
        build: impl FnOnce() -> T,
    ) -> T {
        let key = fs::metadata(f)
            .ok()
            .map(|m| (m.modified().unwrap_or(SystemTime::UNIX_EPOCH), m.len()));
        let mut m = map
            .entries
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(k) = key
            && let Some(pos) = m.iter().position(|(p, hk, _)| p == f && *hk == k)
        {
            let hit = m.remove(pos);
            let v = hit.2.clone();
            m.push(hit);
            return v;
        }
        let v = build();
        if let Some(k) = key {
            m.retain(|(p, _, _)| p != f);
            m.push((f.to_path_buf(), k, v.clone()));
            let over = m.len().saturating_sub(map.cap);
            m.drain(..over);
        }
        v
    }

    fn scan(&self, f: &Path, names: &Names, sub: bool) -> Arc<Scan> {
        let names = names.clone();
        Self::cached(&self.scans, f, || Arc::new(scan_lines(f, &names, sub)))
    }

    /// The turn ledger of a transcript, cached by mtime + size.
    fn ledger(&self, f: &Path, names: &Names, main: bool) -> Arc<RawLedger> {
        let names = names.clone();
        Self::cached(&self.ledgers, f, || {
            Arc::new(scan_ledger_lines(f, &names, main))
        })
    }

    /// Main transcript + its subagents, merged, ordered, consecutive duplicates removed.
    fn session(&self, f: &Path, names: &Names) -> (Arc<Scan>, Vec<RawEvent>) {
        let scan = self.scan(f, names, false);
        let mut events = scan.events.clone();
        let sub_dir = f.with_extension("").join("subagents");
        let mut subs: Vec<PathBuf> = fs::read_dir(&sub_dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "jsonl"))
            .collect();
        subs.sort();
        for s in subs {
            events.extend(self.scan(&s, names, true).events.iter().cloned());
        }
        events.sort_by(|a, b| ts_str(a).cmp(ts_str(b)));
        events
            .dedup_by(|e, prev| prev.step == e.step && prev.node == e.node && prev.file == e.file);
        (scan, events)
    }
}

fn ts_str(e: &RawEvent) -> &str {
    e.ts.as_ref().map_or("", IsoTimestamp::as_str)
}

fn to_events(raw: Vec<RawEvent>, start: Option<&IsoTimestamp>) -> Vec<TraceEvent> {
    let t0 = start.and_then(IsoTimestamp::instant);
    raw.into_iter()
        .filter_map(|e| {
            let dt = match (t0, e.ts.as_ref().and_then(IsoTimestamp::instant)) {
                (Some(a), Some(b)) => Seconds::between(a, b),
                _ => Seconds::ZERO,
            };
            Some(match e.step {
                Step::Invoke => TraceEvent::Invoke {
                    dt,
                    node: e.node,
                    sub: e.sub,
                },
                Step::Read => TraceEvent::Read {
                    dt,
                    node: e.node,
                    file: FileName::skill_md(),
                    sub: e.sub,
                },
                Step::Ref => TraceEvent::Ref {
                    dt,
                    node: e.node,
                    file: RelPath::parse(e.file).ok()?,
                    sub: e.sub,
                },
            })
        })
        .collect()
}

fn skill_names(repo_dir: &Path) -> Names {
    repo::list(repo_dir)
        .into_iter()
        .map(|s| (s.name.as_str().to_owned(), s.name))
        .collect()
}

/// Every `<project>/<session>.jsonl`, newest first.
fn session_files(base: &Path) -> Vec<PathBuf> {
    let mut out: Vec<(SystemTime, PathBuf)> = fs::read_dir(base)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|p| p.file_type().is_ok_and(|t| t.is_dir()))
        .flat_map(|p| fs::read_dir(p.path()).into_iter().flatten().flatten())
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "jsonl"))
        .filter_map(|p| Some((fs::metadata(&p).ok()?.modified().ok()?, p)))
        .collect();
    out.sort_by_key(|e| std::cmp::Reverse(e.0));
    out.into_iter().map(|(_, p)| p).collect()
}

fn file_name(p: &Path) -> &str {
    p.file_name().and_then(|n| n.to_str()).unwrap_or_default()
}

fn short_id(f: &Path) -> Option<ShortSessionId> {
    ShortSessionId::parse(file_name(f).get(..8)?).ok()
}

fn task(scan: &Scan) -> String {
    if scan.task.is_empty() {
        NO_PROMPT.to_owned()
    } else {
        scan.task.clone()
    }
}

fn model(scan: &Scan) -> ModelId {
    ModelId::parse(scan.model.clone()).unwrap_or_else(|_| ModelId::unknown())
}

/// A usage-log session from another machine: skill events are known, the
/// transcript is not on this host.
#[derive(Debug, Clone)]
pub struct FleetSession {
    /// Short session id.
    pub id: ShortSessionId,
    /// Machine that logged the events.
    pub host: String,
    /// First logged event.
    pub first: Option<IsoTimestamp>,
    /// Last logged event.
    pub last: Option<IsoTimestamp>,
    /// (ts, skill) in log order.
    pub events: Vec<(IsoTimestamp, SkillName)>,
}

/// Sessions in the usage log grouped by host + short id, skipping this host
/// (its sessions have real transcripts).
#[must_use]
pub fn fleet_sessions(cfg: &Config) -> Vec<FleetSession> {
    let rows = crate::usage::read(cfg.usage_log.as_deref());
    let mut order: Vec<(String, ShortSessionId)> = Vec::new();
    let mut map: HashMap<(String, ShortSessionId), FleetSession> = HashMap::new();
    for r in rows {
        let (Some(session), name) = (r.session.clone(), r.name.clone()) else {
            continue;
        };
        let host = r.host.as_str().to_owned();
        if host == cfg.trace_host.as_str() {
            continue;
        }
        let key = (host.clone(), session.clone());
        let e = map.entry(key.clone()).or_insert_with(|| {
            order.push(key.clone());
            FleetSession {
                id: session.clone(),
                host: host.clone(),
                first: None,
                last: None,
                events: Vec::new(),
            }
        });
        if e.first.is_none() || e.first.as_ref().is_some_and(|f| r.ts.as_str() < f.as_str()) {
            e.first = Some(r.ts.clone());
        }
        if e.last.is_none() || e.last.as_ref().is_some_and(|f| r.ts.as_str() > f.as_str()) {
            e.last = Some(r.ts.clone());
        }
        e.events.push((r.ts.clone(), name));
    }
    order.into_iter().filter_map(|k| map.remove(&k)).collect()
}

/// `/api/traces`: the newest `limit` sessions that touched a skill — this
/// host's transcripts plus thin cards for every other machine in the usage log.
#[must_use]
pub fn traces(cfg: &Config, cache: &Cache, limit: usize) -> Traces {
    let names = skill_names(&cfg.repo);
    let mut out = Vec::new();
    if let Some(base) = &cfg.cc_projects {
        for f in session_files(base).into_iter().take(SCAN_FILES) {
            if too_big_for_warm(&f) {
                continue;
            }
            let Some(id) = short_id(&f) else { continue };
            let (scan, events) = cache.session(&f, &names);
            if events.is_empty() {
                continue;
            }
            let start = scan
                .first
                .clone()
                .or_else(|| events.first().and_then(|e| e.ts.clone()));
            out.push(Trace {
                id,
                task: task(&scan),
                host: cfg.trace_host.clone(),
                model: model(&scan),
                project: f.parent().map_or_default(file_name).to_owned(),
                events: to_events(events, start.as_ref()),
                started: start,
                thin: false,
            });
        }
    }
    let fleet = fleet_sessions(cfg);
    let fleet_n = fleet.len();
    for fs in fleet {
        let Some(start) = fs.first.clone() else {
            continue;
        };
        let events: Vec<TraceEvent> = fs
            .events
            .iter()
            .filter_map(|(ts, name)| {
                let dt = Seconds::between(start.instant()?, ts.instant()?);
                Some(TraceEvent::Invoke {
                    dt,
                    node: name.clone(),
                    sub: false,
                })
            })
            .collect();
        out.push(Trace {
            id: fs.id,
            task: format!(
                "(ran on {} — transcript not on {})",
                fs.host, cfg.trace_host
            ),
            host: HostName::parse(fs.host.clone()).unwrap_or_else(|_| cfg.trace_host.clone()),
            model: ModelId::unknown(),
            project: String::new(),
            events,
            started: Some(start),
            thin: true,
        });
    }
    out.sort_by_key(|t| std::cmp::Reverse(t.started.clone()));
    out.truncate(limit);
    Traces {
        traces: out,
        source: format!(
            "{} transcripts + usage log (fleet machines: {fleet_n} sessions)",
            cfg.trace_host
        ),
        fleet: crate::api::Fleet {
            sessions: UseCount::new(u64::try_from(fleet_n).unwrap_or(u64::MAX)),
            local: UseCount::ZERO,
        },
        generated_at: IsoTimestamp::now(),
    }
}

/// One `agent-*.meta.json` row: (agent, toolUseId, agentType, description).
type SubMetaRaw = (String, String, String, String);

/// Subagent metas of a session: `agent-<id>` suffix → meta.
fn subagent_metas(sid_dir: &Path) -> Vec<(String, String, String, String)> {
    // (agent, toolUseId, agentType, description)
    let sd = sid_dir.join("subagents");
    let mut out: Vec<SubMetaRaw> = Vec::new();
    let mut mfs: Vec<PathBuf> = fs::read_dir(sd)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.extension().is_some_and(|x| x == "json") && file_name(p).ends_with(".meta.json")
        })
        .collect();
    mfs.sort();
    for mf in mfs {
        let stem = file_name(&mf)
            .strip_prefix("agent-")
            .and_then(|s| s.strip_suffix(".meta.json"))
            .unwrap_or_default()
            .to_owned();
        let Ok(v) = serde_json::from_slice::<Value>(&fs::read(&mf).unwrap_or_default()) else {
            continue;
        };
        let at = |k: &str| {
            v.get(k)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned()
        };
        out.push((stem, at("toolUseId"), at("agentType"), at("description")));
    }
    out
}

/// The per-turn observed context change: the first gateway call at/after each
/// turn minus the last call before it. A >20% drop marks a compaction reset.
fn apply_deltas(turns: &mut [LedgerTurn], growth: &[crate::api::GrowthPoint]) {
    let mut prev: u64 = 0;
    for t in turns {
        let post = growth
            .iter()
            .find(|g| g.dt >= t.dt)
            .map(|g| g.input.get())
            // no call at/after this turn: the last observed context is the
            // best estimate (0 only when the gateway never logged this session)
            .or_else(|| growth.iter().map(|g| g.input.get()).next_back())
            .unwrap_or(0);
        t.pre = TokenCount::new(prev);
        t.post = TokenCount::new(post);
        t.delta = TokenCount::new(post.saturating_sub(prev));
        t.reset = prev > 0 && post * 100 < prev * 80;
        prev = post;
    }
}

fn skill_weights(
    all: &[repo::LoadedSkill],
    touched: &HashSet<SkillName>,
    refs_read: &BTreeMap<String, BTreeSet<String>>,
) -> BTreeMap<SkillName, SkillWeight> {
    all.iter()
        .filter(|s| touched.contains(&s.at.name))
        .map(|s| {
            let md_bytes = fs::metadata(s.at.dir.join("SKILL.md")).map_or(0, |m| m.len());
            let read: u64 = refs_read.get(s.at.name.as_str()).map_or(0, |files| {
                files
                    .iter()
                    .map(|f| {
                        fs::metadata(s.at.dir.join("references").join(f)).map_or(0, |m| m.len())
                    })
                    .sum()
            });
            let (md, refs) = (
                TokenCount::from_chars(md_bytes),
                TokenCount::from_chars(read),
            );
            (
                s.at.name.clone(),
                SkillWeight {
                    est: TokenCount::new(md.get() + refs.get()),
                    skillmd: md,
                    refs,
                    path: s.at.path.clone(),
                },
            )
        })
        .collect()
}

/// `/api/trace-detail`: one session with skill weights and gateway growth.
/// `sub` selects a subagent's own ledger instead of the parent's.
#[must_use]
#[allow(clippy::too_many_lines)]
pub fn trace_detail(
    cfg: &Config,
    cache: &Cache,
    id: &ShortSessionId,
    sub: Option<&str>,
) -> Option<TraceDetail> {
    let names = skill_names(&cfg.repo);
    let all = repo::load_all(&cfg.repo);

    // Thin fleet session: events from the usage log only.
    let local = cfg.cc_projects.as_ref().and_then(|base| {
        session_files(base)
            .into_iter()
            .find(|p| file_name(p).starts_with(id.as_str()))
    });
    if local.is_none() {
        let fs = fleet_sessions(cfg).into_iter().find(|fs| &fs.id == id)?;
        let start = fs.first.clone()?;
        let events: Vec<TraceEvent> = fs
            .events
            .iter()
            .filter_map(|(ts, name)| {
                Some(TraceEvent::Invoke {
                    dt: Seconds::between(start.instant()?, ts.instant()?),
                    node: name.clone(),
                    sub: false,
                })
            })
            .collect();
        let growth = gateway::growth(
            cfg.gateway_db.as_deref(),
            id,
            start.instant()?,
            events.last().map_or(Seconds::ZERO, TraceEvent::dt),
        );
        return Some(TraceDetail {
            id: id.clone(),
            task: format!(
                "(ran on {} — transcript not on {})",
                fs.host, cfg.trace_host
            ),
            host: HostName::parse(fs.host).unwrap_or_else(|_| cfg.trace_host.clone()),
            model: ModelId::unknown(),
            started: Some(start),
            events,
            skills: BTreeMap::new(),
            growth,
            base_tokens: TokenCount::from_chars(catalog::base_chars(&all)),
            base_parts: BTreeMap::new(),
            turns: Vec::new(),
            subs: Vec::new(),
            sub: None,
            truncated: false,
            orphan_results: 0,
            thin: true,
            generated_at: IsoTimestamp::now(),
        });
    }
    let f = local?;
    let sid_dir = f.with_extension("");
    let project = f.parent().map_or_default(file_name).to_owned();
    let (scan, raw) = cache.session(&f, &names);
    let parent_start = scan
        .first
        .clone()
        .or_else(|| raw.first().and_then(|e| e.ts.clone()));

    // Which transcript holds the ledger we are showing.
    let (ledger_f, events_raw, led_scan) = match sub {
        Some(agent) => {
            let f = sid_dir
                .join("subagents")
                .join(format!("agent-{agent}.jsonl"));
            let scan = cache.scan(&f, &names, true);
            (f, scan.events.clone(), scan)
        }
        None => (f.clone(), raw.clone(), scan.clone()),
    };
    let led = cache.ledger(&ledger_f, &names, sub.is_none());
    let start = parent_start
        .clone()
        .or_else(|| led_scan.first.clone())
        .or_else(|| led.first.clone());
    let events = to_events(events_raw, start.as_ref());

    // Growth window: to the last event (turn ledger included), capped at a week.
    let last_dt = led
        .turns
        .last()
        .map_or(Seconds::ZERO, |t| t.dt)
        .max(events.last().map_or(Seconds::ZERO, TraceEvent::dt));
    let growth = start
        .as_ref()
        .and_then(IsoTimestamp::instant)
        .map_or_default(|t| gateway::growth(cfg.gateway_db.as_deref(), id, t, last_dt));

    // Turn ledger → API turns with observed deltas.
    let metas = subagent_metas(&sid_dir);
    let by_tool_use: HashMap<&str, &str> = metas
        .iter()
        .map(|(agent, tool_use, _, _)| (tool_use.as_str(), agent.as_str()))
        .collect();
    let t0 = start.as_ref().and_then(IsoTimestamp::instant);
    let mut turns: Vec<LedgerTurn> = led
        .turns
        .iter()
        .enumerate()
        .map(|(i, t)| LedgerTurn {
            i,
            dt: match (t0, t.ts.as_ref().and_then(IsoTimestamp::instant)) {
                (Some(a), Some(b)) => Seconds::between(a, b),
                _ => Seconds::ZERO,
            },
            gen_out: t.gen_out,
            calls: t
                .calls
                .iter()
                .map(|c| LedgerCall {
                    tool: c.tool.clone(),
                    kind: c.kind,
                    target: c.target.clone(),
                    est_in: TokenCount::new(c.est_in),
                    err: c.err,
                    sub: by_tool_use.get(c.id.as_str()).map(ToString::to_string),
                })
                .collect(),
            pre: TokenCount::ZERO,
            post: TokenCount::ZERO,
            delta: TokenCount::ZERO,
            reset: false,
        })
        .collect();
    apply_deltas(&mut turns, &growth);

    // Honest skill weights + the always-on floor split.
    let touched: HashSet<SkillName> = events.iter().map(TraceEvent::node).cloned().collect();
    let skills = skill_weights(&all, &touched, &led.refs_read);
    let mut base_parts = BTreeMap::new();
    base_parts.insert(
        "listing".to_owned(),
        TokenCount::from_chars(catalog::base_chars(&all)),
    );
    let main_md = fs::metadata(cfg.repo.join("MAIN.md")).map_or(0, |m| m.len());
    if main_md > 0 {
        base_parts.insert("main_md".to_owned(), TokenCount::from_chars(main_md));
    }
    if let Some(proj) = cfg.cc_projects.as_ref().map(|b| b.join(&project)) {
        let mem = fs::metadata(proj.join("memory").join("MEMORY.md")).map_or(0, |m| m.len());
        if mem > 0 {
            base_parts.insert("memory_md".to_owned(), TokenCount::from_chars(mem));
        }
    }

    Some(TraceDetail {
        id: id.clone(),
        task: match sub {
            Some(agent) => metas.iter().find(|(a, _, _, _)| a == agent).map_or_else(
                || format!("subagent {agent}"),
                |(_, _, _, d)| {
                    if d.is_empty() {
                        format!("subagent {agent}")
                    } else {
                        d.clone()
                    }
                },
            ),
            None => task(&led_scan),
        },
        host: cfg.trace_host.clone(),
        model: model(&led_scan),
        started: start,
        events,
        skills,
        growth,
        base_tokens: *base_parts.get("listing").unwrap_or(&TokenCount::ZERO),
        base_parts,
        turns,
        subs: metas
            .into_iter()
            .map(|(agent, _, agent_type, description)| SubMeta {
                agent,
                agent_type,
                description,
            })
            .collect(),
        sub: sub.map(ToString::to_string),
        truncated: led.truncated,
        orphan_results: led.orphan_results,
        thin: false,
        generated_at: IsoTimestamp::now(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn user_text_skips_meta_and_collapses() {
        assert_eq!(
            user_text(Some(&Value::String("  fix   the\nbuild ".into()))),
            "fix the build"
        );
        assert_eq!(user_text(Some(&Value::String("<command-name>".into()))), "");
    }

    #[test]
    fn skill_path_handles_library() {
        let mut names = Names::new();
        if let Ok(n) = SkillName::parse("deploy") {
            names.insert("deploy".into(), n);
        }
        let p = skill_path(
            "/h/.claude/skills/library/ops/deploy/references/a.md",
            &names,
        );
        assert_eq!(p.map(|(_, r)| r).as_deref(), Some("references/a.md"));
        let p = skill_path("/h/.claude/skills/deploy/SKILL.md", &names);
        assert_eq!(p.map(|(_, r)| r).as_deref(), Some("SKILL.md"));
        assert!(skill_path("/h/.claude/skills/nope/SKILL.md", &names).is_none());
    }

    fn write_lines(dir: &Path, name: &str, lines: &[String]) -> PathBuf {
        let f = dir.join(name);
        let joined = lines.join("\n");
        fs::write(&f, &joined).ok();
        f
    }

    fn names_with(n: &str) -> Names {
        let mut names = Names::new();
        if let Ok(n2) = SkillName::parse(n) {
            names.insert(n.to_owned(), n2);
        }
        names
    }

    #[test]
    fn ledger_pairs_calls_with_results_and_sizes_them() {
        let dir = std::env::temp_dir().join(format!("sv-ledger-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let names = names_with("deploy");
        let f = write_lines(
            &dir,
            "ab12cd34-1111-2222-3333-444444444444.jsonl",
            &[
                r#"{"type":"user","timestamp":"2026-12-01T10:00:00.000Z","message":{"content":"run the deploy check"}}"#.to_owned(),
                r#"{"type":"assistant","timestamp":"2026-12-01T10:00:02.000Z","message":{"model":"test-model","content":[{"type":"text","text":"checking"},{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"ls"}},{"type":"tool_use","id":"t2","name":"Read","input":{"file_path":"/h/.claude/skills/deploy/SKILL.md"}}]}}"#.to_owned(),
                r#"{"type":"user","timestamp":"2026-12-01T10:00:03.000Z","message":{"content":[{"type":"tool_result","tool_use_id":"t1","content":"file1\nfile2\nfile3\n"}]}}"#.to_owned(),
                // sidechain lines are skipped: subagents have their own files
                r#"{"type":"assistant","isSidechain":true,"timestamp":"2026-12-01T10:00:04.000Z","message":{"content":[{"type":"tool_use","id":"t3","name":"Bash","input":{"command":"hidden"}}]}}"#.to_owned(),
                r#"{"type":"user","timestamp":"2026-12-01T10:00:05.000Z","message":{"content":[{"type":"tool_result","tool_use_id":"t2","is_error":true,"content":"boom"}]}}"#.to_owned(),
            ],
        );
        let led = scan_ledger_lines(&f, &names, true);
        assert_eq!(led.turns.len(), 1);
        assert_eq!(led.task, "run the deploy check");
        assert_eq!(led.model, "test-model");
        let turn = led.turns.first().unwrap_or_else(|| unreachable!());
        let bash = turn.calls.first();
        let read = turn.calls.get(1);
        assert_eq!(turn.calls.len(), 2);
        let bash = bash.unwrap_or_else(|| unreachable!());
        let read = read.unwrap_or_else(|| unreachable!());
        // 18 chars of result text = 4 estimated tokens
        assert_eq!(bash.est_in, 4);
        assert!(!bash.err);
        assert!(read.err);
        // the sidechain call never entered the ledger, its result is not an orphan
        assert_eq!(led.orphan_results, 0);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn deltas_follow_the_gateway_and_flag_resets() {
        let mk_turn = |i: usize, dt: u64| LedgerTurn {
            i,
            dt: Seconds::new(dt),
            gen_out: TokenCount::ZERO,
            calls: Vec::new(),
            pre: TokenCount::ZERO,
            post: TokenCount::ZERO,
            delta: TokenCount::ZERO,
            reset: false,
        };
        let growth = vec![
            crate::api::GrowthPoint {
                dt: Seconds::new(1),
                input: TokenCount::new(10_000),
                output: TokenCount::ZERO,
                model: ModelId::unknown(),
            },
            crate::api::GrowthPoint {
                dt: Seconds::new(2),
                input: TokenCount::new(12_000),
                output: TokenCount::ZERO,
                model: ModelId::unknown(),
            },
            // a >20% drop: compaction
            crate::api::GrowthPoint {
                dt: Seconds::new(3),
                input: TokenCount::new(4_000),
                output: TokenCount::ZERO,
                model: ModelId::unknown(),
            },
        ];
        let mut turns = vec![mk_turn(0, 1), mk_turn(1, 2), mk_turn(2, 3)];
        apply_deltas(&mut turns, &growth);
        let (a, b, c) = (turns.first(), turns.get(1), turns.get(2));
        let (a, b, c) = (
            a.unwrap_or_else(|| unreachable!()),
            b.unwrap_or_else(|| unreachable!()),
            c.unwrap_or_else(|| unreachable!()),
        );
        assert_eq!(a.pre.get(), 0);
        assert_eq!(a.post.get(), 10_000);
        assert_eq!(b.post.get(), 12_000);
        assert_eq!(b.delta.get(), 2_000);
        assert!(!b.reset);
        assert!(c.reset);
        assert_eq!(c.post.get(), 4_000);
        // a turn after the last gateway call keeps the last observed context
        let mut turns = vec![mk_turn(0, 99)];
        apply_deltas(&mut turns, &growth);
        let t = turns.first().unwrap_or_else(|| unreachable!());
        assert_eq!(t.post.get(), 4_000);
        assert_eq!(t.delta.get(), 4_000);
    }
}
