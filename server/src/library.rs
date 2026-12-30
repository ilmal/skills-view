//! The set of sessions on this machine: transcript discovery, summaries for
//! lists and patterns, and full sessions on demand.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use schemars::JsonSchema;
use serde::Serialize;

use crate::gateway;
use crate::repo;
use crate::session::{self, Names, Session, SessionCache};
use crate::types::{IsoTimestamp, ModelId, ShortSessionId, SkillName, TokenCount};

/// A session in a list: enough to choose one and to compare many.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct SessionSummary {
    /// Short id.
    pub id: ShortSessionId,
    /// Project folder.
    pub project: String,
    /// First prompt.
    pub task: String,
    /// First timestamp.
    pub started: Option<IsoTimestamp>,
    /// Last timestamp.
    pub ended: Option<IsoTimestamp>,
    /// Models used.
    pub models: Vec<ModelId>,
    /// Model calls.
    pub turns: usize,
    /// Tool calls.
    pub calls: usize,
    /// Subagents started.
    pub subagents: usize,
    /// Largest context.
    pub peak_context: TokenCount,
    /// Context of the first turn.
    pub first_context: TokenCount,
    /// Resets.
    pub resets: usize,
    /// Spikes.
    pub spikes: usize,
    /// Wall time.
    pub wall_ms: u64,
    /// Active time: model + tools.
    pub active_ms: u64,
    /// Turns before the first skill touch.
    pub turns_before_first_skill: Option<usize>,
    /// Skills touched, in order.
    pub skills: Vec<SkillName>,
    /// Summed output tokens.
    pub output_tokens: TokenCount,
    /// Skills touched, with when and how.
    pub touched: Vec<TouchSummary>,
    /// Turns per model (routed when `router_log`).
    pub by_model: Vec<ModelStat>,
    /// Turns read with a cold cache.
    pub cold_turns: usize,
    /// Whether the router log named the models.
    pub router_log: bool,
}

impl SessionSummary {
    fn of(s: &Session) -> Self {
        let m = &s.metrics;
        Self {
            id: s.id.clone(),
            project: s.project.clone(),
            task: s.task.clone(),
            started: s.started.clone(),
            ended: s.ended.clone(),
            models: s.models.clone(),
            turns: s.turns.len(),
            calls: s.calls.len(),
            subagents: s.subagents.len(),
            peak_context: m.peak_context,
            first_context: m.first_context,
            resets: m.resets,
            spikes: m.spikes.len(),
            wall_ms: m.time.wall_ms,
            active_ms: m.time.model_ms.saturating_add(m.time.tool_ms),
            turns_before_first_skill: m.discovery.turns_before_first_skill,
            skills: m
                .discovery
                .touched
                .iter()
                .map(|t| t.skill.clone())
                .collect(),
            output_tokens: m.output_tokens,
            touched: m
                .discovery
                .touched
                .iter()
                .map(|t| TouchSummary {
                    skill: t.skill.clone(),
                    first_turn: t.first_turn,
                    invoked: t.invoked,
                    tokens: t.tokens,
                })
                .collect(),
            by_model: by_model(s),
            cold_turns: s.turns.iter().filter(|t| t.cold).count(),
            router_log: s.turns.iter().any(|t| t.routed.is_some()),
        }
    }
}

fn by_model(s: &Session) -> Vec<ModelStat> {
    let mut ms_by_turn: HashMap<usize, u64> = HashMap::new();
    for sp in &s.spans {
        if sp.lane == session::Lane::Model
            && let Some(t) = sp.turn
        {
            *ms_by_turn.entry(t).or_default() += sp.end_ms.saturating_sub(sp.start_ms);
        }
    }
    let mut out: Vec<ModelStat> = Vec::new();
    for t in &s.turns {
        let model = t.routed.clone().unwrap_or_else(|| t.model.clone());
        if model.as_str().is_empty() {
            continue;
        }
        let i = if let Some(i) = out.iter().position(|m| m.model == model) {
            i
        } else {
            out.push(ModelStat {
                model,
                turns: 0,
                cold: 0,
                output: TokenCount::ZERO,
                model_ms: 0,
                switches_in: 0,
            });
            out.len() - 1
        };
        if let Some(m) = out.get_mut(i) {
            m.turns += 1;
            m.cold += usize::from(t.cold);
            m.output = m.output.plus(t.usage.output);
            m.model_ms += ms_by_turn.get(&t.idx).copied().unwrap_or(0);
            m.switches_in += usize::from(matches!(t.why, Some(session::Why::Switch { .. })));
        }
    }
    out.sort_by_key(|m| std::cmp::Reverse(m.turns));
    out
}

type Key = (SystemTime, u64);

/// A skill a session touched, for cross-session patterns.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct TouchSummary {
    /// The skill.
    pub skill: SkillName,
    /// The first turn that touched it.
    pub first_turn: usize,
    /// Reached through the Skill tool (vs. read directly).
    pub invoked: bool,
    /// Estimated tokens it added.
    pub tokens: TokenCount,
}

/// One model's share of a session, as routed when the router log is known.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct ModelStat {
    /// The model.
    pub model: ModelId,
    /// Turns it answered.
    pub turns: usize,
    /// Of those, read with a cold cache.
    pub cold: usize,
    /// Output tokens it wrote.
    pub output: TokenCount,
    /// Time it spent generating, in ms.
    pub model_ms: u64,
    /// Jumps of 2k+ caused by switching to it.
    pub switches_in: usize,
}

/// Transcripts under one `projects` folder.
#[derive(Debug)]
pub struct Library {
    projects: Option<PathBuf>,
    gateway: Option<PathBuf>,
    repo: PathBuf,
    full: SessionCache,
    summaries: Mutex<HashMap<PathBuf, (Key, SessionSummary)>>,
}

fn key(p: &Path) -> Option<Key> {
    let md = fs::metadata(p).ok()?;
    Some((md.modified().ok()?, md.len()))
}

impl Library {
    /// A library over `projects` (Claude Code's `~/.claude/projects`), with
    /// skill names from `repo`.
    #[must_use]
    pub fn new(projects: Option<PathBuf>, repo: PathBuf, gateway: Option<PathBuf>) -> Self {
        Self {
            projects,
            gateway,
            repo,
            full: SessionCache::default(),
            summaries: Mutex::new(HashMap::new()),
        }
    }

    /// Skill names in the repo now.
    #[must_use]
    pub fn names(&self) -> Names {
        repo::list(&self.repo)
            .into_iter()
            .map(|s| (s.name.as_str().to_owned(), s.name))
            .collect()
    }

    /// Main transcripts, newest first.
    #[must_use]
    pub fn files(&self) -> Vec<PathBuf> {
        let Some(base) = &self.projects else {
            return Vec::new();
        };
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

    /// The transcript of a short id.
    #[must_use]
    pub fn find(&self, id: &ShortSessionId) -> Option<PathBuf> {
        self.files().into_iter().find(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with(id.as_str()))
        })
    }

    /// A full session.
    #[must_use]
    pub fn session(&self, id: &ShortSessionId) -> Option<Arc<Session>> {
        let f = self.find(id)?;
        self.full
            .get(&f, &self.names(), true, &|s| self.route(id, s))
    }

    /// Join the router's upstream calls (requests from subagents carry the
    /// parent session's id too).
    fn route(&self, id: &ShortSessionId, s: &mut Session) {
        let at = |t: &Option<crate::types::IsoTimestamp>| {
            t.as_ref().and_then(crate::types::IsoTimestamp::instant)
        };
        if let (Some(from), Some(to)) = (at(&s.started), at(&s.ended)) {
            let legs = gateway::legs(self.gateway.as_deref(), id, from, to);
            session::route(s, &legs);
        }
    }

    /// A subagent of a session, as its own session.
    #[must_use]
    pub fn subagent(&self, id: &ShortSessionId, agent: &str) -> Option<Arc<Session>> {
        let f = session::subagent_file(&self.find(id)?, agent)?;
        self.full
            .get(&f, &self.names(), false, &|s| self.route(id, s))
    }

    /// Summaries of the newest `limit` sessions that made at least one model call.
    /// Uncached sessions are parsed first, then joined to the router log in
    /// one batched pass (see `gateway::legs_many`).
    #[must_use]
    pub fn summaries(&self, limit: usize) -> Vec<SessionSummary> {
        enum Slot {
            Done(Box<SessionSummary>),
            Parsed(PathBuf, (SystemTime, u64), Box<Session>),
        }
        let names = self.names();
        let mut slots = Vec::new();
        let mut kept = 0;
        for f in self.files() {
            if kept >= limit {
                break;
            }
            let Some(k) = key(&f) else { continue };
            if k.1 > crate::transcripts::LEDGER_MAX_BYTES {
                continue;
            }
            let cached = self
                .summaries
                .lock()
                .ok()
                .and_then(|m| m.get(&f).filter(|(ck, _)| *ck == k).map(|(_, s)| s.clone()));
            if let Some(s) = cached {
                if s.turns > 0 {
                    kept += 1;
                    slots.push(Slot::Done(Box::new(s)));
                }
                continue;
            }
            // Parse without keeping the full session: summaries only.
            let Some(s) = session::parse(&f, &names, true) else {
                continue;
            };
            if !s.turns.is_empty() {
                kept += 1;
            }
            slots.push(Slot::Parsed(f, k, Box::new(s)));
        }
        let at = |t: &Option<crate::types::IsoTimestamp>| {
            t.as_ref().and_then(crate::types::IsoTimestamp::instant)
        };
        let wants: Vec<_> = slots
            .iter()
            .filter_map(|sl| match sl {
                Slot::Parsed(_, _, s) => Some((s.id.clone(), at(&s.started)?, at(&s.ended)?)),
                Slot::Done(_) => None,
            })
            .collect();
        let mut legs = gateway::legs_many(self.gateway.as_deref(), &wants);
        let mut out = Vec::new();
        for sl in slots {
            let sum = match sl {
                Slot::Done(s) => *s,
                Slot::Parsed(f, k, mut s) => {
                    if wants.iter().any(|w| w.0 == s.id) {
                        let l = legs.remove(&s.id).unwrap_or_default();
                        session::route(&mut s, &l);
                    }
                    let sum = SessionSummary::of(&s);
                    if let Ok(mut m) = self.summaries.lock() {
                        m.insert(f, (k, sum.clone()));
                    }
                    sum
                }
            };
            if sum.turns > 0 {
                out.push(sum);
            }
        }
        out
    }
}
