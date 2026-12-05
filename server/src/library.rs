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
        }
    }
}

type Key = (SystemTime, u64);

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
    #[must_use]
    pub fn summaries(&self, limit: usize) -> Vec<SessionSummary> {
        let names = self.names();
        let mut out = Vec::new();
        for f in self.files() {
            if out.len() >= limit {
                break;
            }
            let Some(k) = key(&f) else { continue };
            let cached = self
                .summaries
                .lock()
                .ok()
                .and_then(|m| m.get(&f).filter(|(ck, _)| *ck == k).map(|(_, s)| s.clone()));
            let sum = if let Some(s) = cached {
                s
            } else {
                // Parse without keeping the full session: summaries only.
                let Some(s) = session::parse(&f, &names, true) else {
                    continue;
                };
                let sum = SessionSummary::of(&s);
                if let Ok(mut m) = self.summaries.lock() {
                    m.insert(f.clone(), (k, sum.clone()));
                }
                sum
            };
            if sum.turns > 0 {
                out.push(sum);
            }
        }
        out
    }
}
