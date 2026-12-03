//! Snapshot sources: the live repo (server binary) and a fixed snapshot
//! parsed from JSON (demo binary). The demo source has no access to the
//! filesystem or environment.

use std::collections::BTreeMap;

use serde::Deserialize;

use super::model::{Snapshot, Source};
use crate::api::{Context, Meta, Skills, TraceDetail, Traces, Usage};
use crate::catalog;
use crate::config::Config;
use crate::transcripts::{self, Cache};
use crate::types::ShortSessionId;

/// Sessions read for the traces view.
pub const TRACE_LIMIT: usize = 80;

/// Reads the skills repo, usage log and transcripts on every request.
pub struct Live {
    /// Settings.
    pub cfg: Config,
    /// Parsed transcripts.
    pub cache: Cache,
}

impl Source for Live {
    fn snapshot(&self) -> Snapshot {
        Snapshot {
            meta: catalog::meta(&self.cfg),
            skills: catalog::skills(&self.cfg),
            context: catalog::context(&self.cfg),
            usage: catalog::usage(&self.cfg),
            traces: transcripts::traces(&self.cfg, &self.cache, TRACE_LIMIT),
        }
    }

    fn detail(&self, id: &ShortSessionId) -> Option<TraceDetail> {
        transcripts::trace_detail(&self.cfg, &self.cache, id)
    }

    fn live(&self) -> bool {
        true
    }
}

#[derive(Deserialize)]
struct DemoSnapshot {
    meta: Meta,
    skills: Skills,
    context: Context,
    usage: Usage,
    traces: Traces,
}

#[derive(Deserialize)]
struct DemoFile {
    snapshot: DemoSnapshot,
    details: BTreeMap<ShortSessionId, TraceDetail>,
}

/// A fixed snapshot, validated through the same branded types as live data.
pub struct Demo {
    snap: Snapshot,
    details: BTreeMap<ShortSessionId, TraceDetail>,
}

impl Demo {
    /// Parse the demo file (`{snapshot, details}`).
    pub fn from_json(json: &str) -> Result<Self, serde_json::Error> {
        let f: DemoFile = serde_json::from_str(json)?;
        let s = f.snapshot;
        Ok(Self {
            snap: Snapshot {
                meta: s.meta,
                skills: s.skills,
                context: s.context,
                usage: s.usage,
                traces: s.traces,
            },
            details: f.details,
        })
    }
}

impl Source for Demo {
    fn snapshot(&self) -> Snapshot {
        self.snap.clone()
    }

    fn detail(&self, id: &ShortSessionId) -> Option<TraceDetail> {
        self.details.get(id).cloned()
    }

    fn live(&self) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn demo_file_parses_through_the_brands() -> Result<(), serde_json::Error> {
        let d = Demo::from_json(include_str!("../../../web/demo/demo-data.json"))?;
        let s = d.snapshot();
        assert!(!s.skills.skills.is_empty());
        assert!(!s.traces.traces.is_empty());
        let first = s.traces.traces.first().map(|t| t.id.clone());
        assert!(first.is_some_and(|id| d.detail(&id).is_some()));
        Ok(())
    }
}
