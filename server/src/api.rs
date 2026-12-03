//! Every JSON shape the API returns. Field names and shapes match the Zod
//! schemas in `web/src/lib/types/api.ts`, which parse them in the browser.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::types::{
    CharCount, DomainName, FileName, HostName, IsoDate, IsoTimestamp, LineCount, ModelId, RelPath,
    Seconds, ShortSessionId, SkillName, TokenCount, UseCount,
};

/// `metadata.kind`, or `unset` when a skill does not declare one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// A task Claude runs end to end.
    Skill,
    /// Diagnose or fix a known problem shape.
    Runbook,
    /// Project-specific traps.
    Gotcha,
    /// Practice that applies across projects.
    Guide,
    /// How a system, machine or repo is wired.
    Map,
    /// A domain knowledge base.
    Reference,
    /// No kind declared.
    Unset,
}

impl Kind {
    /// The six declarable kinds (not `unset`).
    pub const DECLARABLE: [Self; 6] = [
        Self::Skill,
        Self::Runbook,
        Self::Gotcha,
        Self::Guide,
        Self::Map,
        Self::Reference,
    ];

    /// Parse a declared kind; `unset` is not declarable.
    #[must_use]
    pub fn declared(s: &str) -> Option<Self> {
        Self::DECLARABLE.into_iter().find(|k| k.as_str() == s)
    }

    /// The frontmatter spelling.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Skill => "skill",
            Self::Runbook => "runbook",
            Self::Gotcha => "gotcha",
            Self::Guide => "guide",
            Self::Map => "map",
            Self::Reference => "reference",
            Self::Unset => "unset",
        }
    }
}

/// `metadata.status`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    /// In use.
    Active,
    /// Kept for search, not trusted.
    Stale,
}

/// Always-on skills are listed in every session; library skills are found via INDEX.md.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Tier {
    /// Listed in every session.
    #[serde(rename = "always-on")]
    AlwaysOn,
    /// Under `library/<domain>/`.
    #[serde(rename = "library")]
    Library,
}

/// Baby-mode visibility from showcase.json.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Visibility {
    /// On the showcase allow-list.
    Public,
    /// Explicitly personal.
    Personal,
    /// Not classified (hidden in baby mode).
    Unclassified,
}

/// Usage-log event kinds written by `hooks/skill-usage-log.sh`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum UsageKind {
    /// A Skill tool call.
    #[serde(rename = "invoke")]
    Invoke,
    /// A Read of a library SKILL.md.
    #[serde(rename = "read-library")]
    ReadLibrary,
}

// ------------------------------------------------------------------ /api/meta

/// `/api/meta`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Meta {
    /// When this response was built.
    pub generated_at: IsoTimestamp,
    /// Rows in the usage log.
    pub usage_rows: u64,
    /// First usage row's time.
    pub usage_first: Option<IsoTimestamp>,
    /// Last usage row's time.
    pub usage_last: Option<IsoTimestamp>,
    /// The listing budget.
    pub budget_tokens: TokenCount,
}

// ------------------------------------------------------------------ /api/skills

/// Logged uses of one skill.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillUsage {
    /// All uses.
    pub total: UseCount,
    /// Skill tool calls.
    pub invocations: UseCount,
    /// Library SKILL.md reads.
    pub reads: UseCount,
    /// Uses per machine.
    pub hosts: BTreeMap<HostName, UseCount>,
    /// Most recent use.
    pub last: Option<IsoTimestamp>,
}

/// One skill.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Skill {
    /// Folder name.
    pub name: SkillName,
    /// Declared kind.
    pub kind: Kind,
    /// Declared status.
    pub status: Status,
    /// Always-on or library.
    pub tier: Tier,
    /// Library domain, or Core.
    pub domain: DomainName,
    /// `SKILL.md` path in the repo.
    pub path: RelPath,
    /// Frontmatter description.
    pub description: String,
    /// Description length.
    pub desc_chars: CharCount,
    /// `created:`.
    pub created: Option<IsoDate>,
    /// `updated:`.
    pub updated: Option<IsoDate>,
    /// Body length.
    pub lines: LineCount,
    /// Files under `references/`.
    pub references: Vec<FileName>,
    /// Other skills this body names in backticks.
    pub xrefs: Vec<SkillName>,
    /// Logged uses.
    pub usage: SkillUsage,
    /// Baby-mode visibility.
    pub visibility: Visibility,
}

/// `/api/skills`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Skills {
    /// Most-used first, then by name.
    pub skills: Vec<Skill>,
    /// When this response was built.
    pub generated_at: IsoTimestamp,
}

// ------------------------------------------------------------------ /api/context

/// One always-on description and its listing cost.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContextEntry {
    /// Skill.
    pub name: SkillName,
    /// Description.
    pub description: String,
    /// Description length.
    pub chars: CharCount,
    /// Estimated tokens.
    pub tokens_est: TokenCount,
    /// Baby-mode visibility.
    pub visibility: Visibility,
}

/// `/api/context`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Context {
    /// The listing budget.
    pub budget_tokens: TokenCount,
    /// Longest description first.
    pub entries: Vec<ContextEntry>,
    /// Number of always-on skills.
    pub count: u64,
    /// All descriptions' characters.
    pub total_chars: CharCount,
    /// All descriptions' estimated tokens.
    pub total_tokens_est: TokenCount,
    /// Over budget.
    pub overflow: bool,
    /// Least-used descriptions that would be cut if the budget were enforced.
    pub dropped_if_enforced: Vec<SkillName>,
    /// When this response was built.
    pub generated_at: IsoTimestamp,
}

// ------------------------------------------------------------------ /api/usage

/// `/api/usage`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Usage {
    /// Uses per day per machine.
    pub daily: BTreeMap<IsoDate, BTreeMap<HostName, UseCount>>,
    /// Uses per event kind.
    pub kinds: BTreeMap<UsageKind, UseCount>,
    /// The ten most-used skills.
    pub top: Vec<(SkillName, UseCount)>,
    /// Skills with no logged use.
    pub dead: Vec<SkillName>,
    /// Machines seen in the log.
    pub hosts: Vec<HostName>,
    /// Rows in the log.
    pub total: u64,
    /// Shown when the log is empty.
    pub data_note: Option<String>,
    /// When this response was built.
    pub generated_at: IsoTimestamp,
}

// ------------------------------------------------------------------ /api/traces

/// One step of a session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum TraceEvent {
    /// A Skill tool call.
    Invoke {
        /// Seconds since start.
        dt: Seconds,
        /// Skill.
        node: SkillName,
        /// Made by a subagent.
        sub: bool,
    },
    /// A Read of the skill's SKILL.md.
    Read {
        /// Seconds since start.
        dt: Seconds,
        /// Skill.
        node: SkillName,
        /// Always `SKILL.md`.
        file: FileName,
        /// Made by a subagent.
        sub: bool,
    },
    /// A Read of any other file in the skill (references/ prefix dropped).
    Ref {
        /// Seconds since start.
        dt: Seconds,
        /// Skill.
        node: SkillName,
        /// Path inside the skill.
        file: RelPath,
        /// Made by a subagent.
        sub: bool,
    },
}

impl TraceEvent {
    /// The skill this step touched.
    #[must_use]
    pub const fn node(&self) -> &SkillName {
        match self {
            Self::Invoke { node, .. } | Self::Read { node, .. } | Self::Ref { node, .. } => node,
        }
    }
}

/// One session.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Trace {
    /// Short session id.
    pub id: ShortSessionId,
    /// First user prompt, trimmed.
    pub task: String,
    /// Machine the transcripts come from.
    pub host: HostName,
    /// Model.
    pub model: ModelId,
    /// First timestamp in the transcript.
    pub started: Option<IsoTimestamp>,
    /// Claude Code project folder.
    pub project: String,
    /// Steps in order.
    pub events: Vec<TraceEvent>,
}

/// `/api/traces`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Traces {
    /// Newest first.
    pub traces: Vec<Trace>,
    /// Where they came from.
    pub source: String,
    /// When this response was built.
    pub generated_at: IsoTimestamp,
}

// ------------------------------------------------------------------ /api/trace-detail

/// One model call as the gateway saw it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GrowthPoint {
    /// Seconds since start.
    pub dt: Seconds,
    /// Input tokens: the context the model saw.
    pub input: TokenCount,
    /// Output tokens.
    pub output: TokenCount,
    /// Model.
    pub model: ModelId,
}

/// Estimated weight of a skill when read.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillWeight {
    /// SKILL.md + references, bytes ÷ 4.
    pub est: TokenCount,
    /// SKILL.md path.
    pub path: RelPath,
}

/// `/api/trace-detail`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TraceDetail {
    /// Short session id.
    pub id: ShortSessionId,
    /// First user prompt.
    pub task: String,
    /// Machine.
    pub host: HostName,
    /// Model.
    pub model: ModelId,
    /// First timestamp.
    pub started: Option<IsoTimestamp>,
    /// Steps.
    pub events: Vec<TraceEvent>,
    /// Real context size per model call, when a gateway log is configured.
    pub growth: Vec<GrowthPoint>,
    /// Weight of each touched skill.
    pub skills: BTreeMap<SkillName, SkillWeight>,
    /// The always-on listing.
    pub base_tokens: TokenCount,
    /// When this response was built.
    pub generated_at: IsoTimestamp,
}
