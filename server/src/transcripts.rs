//! Traces: real skill paths rebuilt from Claude Code transcripts
//! (`<projects>/<project>/<session>.jsonl`, subagents under `<session>/subagents/`).
//! Only what the transcript proves: Skill tool calls and Reads of files in the
//! skills repo, in order. No inferred reasons or outcomes.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::{self, File};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::SystemTime;

use regex::Regex;
use serde_json::Value;

use crate::api::{SkillWeight, Trace, TraceDetail, TraceEvent, Traces};
use crate::catalog;
use crate::config::Config;
use crate::gateway;
use crate::repo;
use crate::types::{
    FileName, IsoTimestamp, ModelId, RelPath, Seconds, ShortSessionId, SkillName, TokenCount,
};

/// Newest transcripts scanned for `/api/traces`.
const SCAN_FILES: usize = 600;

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

/// mtime + size of a transcript, and its scan.
type Cached = ((SystemTime, u64), Arc<Scan>);

/// Parsed transcripts, keyed by path and invalidated by mtime + size.
#[derive(Debug, Default)]
pub struct Cache(Mutex<HashMap<PathBuf, Cached>>);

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
    fn scan(&self, f: &Path, names: &Names, sub: bool) -> Arc<Scan> {
        let key = fs::metadata(f)
            .ok()
            .map(|m| (m.modified().unwrap_or(SystemTime::UNIX_EPOCH), m.len()));
        let mut map = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let (Some(k), Some((hk, hit))) = (key, map.get(f))
            && *hk == k
        {
            return Arc::clone(hit);
        }
        drop(map);
        let scan = Arc::new(scan_lines(f, names, sub));
        if let Some(k) = key {
            map = self
                .0
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            map.insert(f.to_path_buf(), (k, Arc::clone(&scan)));
        }
        scan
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

/// `/api/traces`: the newest `limit` sessions that touched a skill.
#[must_use]
pub fn traces(cfg: &Config, cache: &Cache, limit: usize) -> Traces {
    let Some(base) = &cfg.cc_projects else {
        return Traces {
            traces: Vec::new(),
            source: "transcripts (CC_PROJECTS not set)".to_owned(),
            generated_at: IsoTimestamp::now(),
        };
    };
    let names = skill_names(&cfg.repo);
    let mut out = Vec::new();
    for f in session_files(base).into_iter().take(SCAN_FILES) {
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
        });
        if out.len() >= limit {
            break;
        }
    }
    Traces {
        traces: out,
        source: format!("{} transcripts", cfg.trace_host),
        generated_at: IsoTimestamp::now(),
    }
}

/// `/api/trace-detail`: one session with skill weights and gateway growth.
#[must_use]
pub fn trace_detail(cfg: &Config, cache: &Cache, id: &ShortSessionId) -> Option<TraceDetail> {
    let base = cfg.cc_projects.as_ref()?;
    let f = session_files(base)
        .into_iter()
        .find(|p| file_name(p).starts_with(id.as_str()))?;
    let names = skill_names(&cfg.repo);
    let (scan, raw) = cache.session(&f, &names);
    let start = scan
        .first
        .clone()
        .or_else(|| raw.first().and_then(|e| e.ts.clone()));
    let events = to_events(raw, start.as_ref());
    let touched: HashSet<&SkillName> = events.iter().map(TraceEvent::node).collect();
    let all = repo::load_all(&cfg.repo);
    let skills: BTreeMap<SkillName, SkillWeight> = all
        .iter()
        .filter(|s| touched.contains(&s.at.name))
        .map(|s| {
            let w = SkillWeight {
                est: TokenCount::from_chars(repo::skill_bytes(&s.at)),
                path: s.at.path.clone(),
            };
            (s.at.name.clone(), w)
        })
        .collect();
    Some(TraceDetail {
        id: id.clone(),
        task: task(&scan),
        host: cfg.trace_host.clone(),
        model: model(&scan),
        growth: start
            .as_ref()
            .and_then(IsoTimestamp::instant)
            .map_or_default(|t| gateway::growth(cfg.gateway_db.as_deref(), id, t)),
        started: start,
        events,
        skills,
        base_tokens: TokenCount::from_chars(catalog::base_chars(&all)),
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
}
