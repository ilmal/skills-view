//! Every JSON shape the API returns. Field names and shapes match the Zod
//! schemas in `web/src/lib/types/api.ts`, which parse them in the browser.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::types::{
    CharCount, DomainName, FileName, HostName, IsoDate, IsoTimestamp, LineCount, ModelId, RelPath,
    Seconds, ShortSessionId, SkillName, TokenCount, UseCount,
};

/// `metadata.kind`, or `unset` when a skill does not declare one.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    PartialOrd,
    Ord,
    Serialize,
    Deserialize,
    schemars::JsonSchema,
)]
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    /// In use.
    Active,
    /// Kept for search, not trusted.
    Stale,
}

/// Always-on skills are listed in every session; library skills are found via INDEX.md.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub enum Tier {
    /// Listed in every session.
    #[serde(rename = "always-on")]
    AlwaysOn,
    /// Under `library/<domain>/`.
    #[serde(rename = "library")]
    Library,
}

/// Baby-mode visibility from showcase.json.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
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
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    PartialOrd,
    Ord,
    Serialize,
    Deserialize,
    schemars::JsonSchema,
)]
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
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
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
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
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
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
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
    /// Last commit that touched its `SKILL.md` (git), if the repo has history.
    pub changed: Option<IsoDate>,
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
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Skills {
    /// Most-used first, then by name.
    pub skills: Vec<Skill>,
    /// When this response was built.
    pub generated_at: IsoTimestamp,
}

// ------------------------------------------------------------------ /api/context

/// One always-on description and its listing cost.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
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
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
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
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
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
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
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

    /// Seconds since the session started.
    #[must_use]
    pub const fn dt(&self) -> Seconds {
        match self {
            Self::Invoke { dt, .. } | Self::Read { dt, .. } | Self::Ref { dt, .. } => *dt,
        }
    }

    /// Made by a subagent.
    #[must_use]
    pub const fn sub(&self) -> bool {
        match self {
            Self::Invoke { sub, .. } | Self::Read { sub, .. } | Self::Ref { sub, .. } => *sub,
        }
    }
}

/// One session.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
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
    /// From the usage log only (another machine; no cn1 transcript).
    #[serde(default)]
    pub thin: bool,
}

/// Sessions in the usage log from other machines: the skill events are known,
/// the transcript (and so the full ledger) is not on this host.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema, Default)]
pub struct Fleet {
    /// Distinct sessions seen in the log over the window.
    pub sessions: UseCount,
    /// Sessions on this host's transcripts (the rest are thin cards).
    pub local: UseCount,
}

/// `/api/traces`.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Traces {
    /// Newest first.
    pub traces: Vec<Trace>,
    /// Where they came from.
    pub source: String,
    /// Fleet machines in the usage log.
    #[serde(default)]
    pub fleet: Fleet,
    /// When this response was built.
    pub generated_at: IsoTimestamp,
}

// ------------------------------------------------------------------ /api/trace-detail

/// One model call as the gateway saw it.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct GrowthPoint {
    /// Seconds since start.
    pub dt: Seconds,
    /// Context the model saw: `input_tokens + cache_read + cache_write`.
    /// (`input_tokens` alone is only the uncached slice and is never plotted.)
    pub input: TokenCount,
    /// Output tokens.
    pub output: TokenCount,
    /// Model.
    pub model: ModelId,
}

/// Estimated weight of a skill when read.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct SkillWeight {
    /// SKILL.md + the references actually read, bytes ÷ 4.
    pub est: TokenCount,
    /// SKILL.md alone, bytes ÷ 4.
    #[serde(default)]
    pub skillmd: TokenCount,
    /// The references actually read, bytes ÷ 4.
    #[serde(default)]
    pub refs: TokenCount,
    /// SKILL.md path.
    pub path: RelPath,
}

/// What a call fetched (`mcp::tool` when an MCP tool, `other` otherwise).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum CallKind {
    /// Skill tool invocation.
    Skill,
    /// File read.
    Read,
    /// Grep / Glob search.
    Search,
    /// Bash command.
    Bash,
    /// `Task` / `Agent` subagent launch.
    Task,
    /// `WebFetch` / `WebSearch`.
    Web,
    /// Plan-mode tools.
    Plan,
    /// `AskUserQuestion`.
    Ask,
    /// `Edit` / `Write` / `NotebookEdit`.
    Edit,
    /// Anything else.
    Other,
}

impl CallKind {
    const NAMES: [(&'static str, Self); 15] = [
        ("Skill", Self::Skill),
        ("Task", Self::Task),
        ("Agent", Self::Task),
        ("Read", Self::Read),
        ("Grep", Self::Search),
        ("Glob", Self::Search),
        ("Bash", Self::Bash),
        ("WebFetch", Self::Web),
        ("WebSearch", Self::Web),
        ("Edit", Self::Edit),
        ("Write", Self::Edit),
        ("NotebookEdit", Self::Edit),
        ("TodoWrite", Self::Plan),
        ("EnterPlanMode", Self::Plan),
        ("ExitPlanMode", Self::Plan),
    ];

    /// From the tool name; `AskUserQuestion` and `mcp__`-prefixed handled too.
    #[must_use]
    pub fn parse(tool: &str) -> Self {
        if tool == "AskUserQuestion" {
            return Self::Ask;
        }
        Self::NAMES
            .into_iter()
            .find(|(n, _)| *n == tool)
            .map_or(Self::Other, |(_, k)| k)
    }

    /// Display label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Skill => "Skill",
            Self::Read => "Read",
            Self::Search => "Search",
            Self::Bash => "Bash",
            Self::Task => "Subagent",
            Self::Web => "Web",
            Self::Plan => "Plan",
            Self::Ask => "Ask",
            Self::Edit => "Edit",
            Self::Other => "Other",
        }
    }
}

/// One tool call inside a turn, with its result's estimated size.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct LedgerCall {
    /// Tool name as the transcript spells it.
    pub tool: String,
    /// Normalized kind.
    pub kind: CallKind,
    /// File path, command, url, pattern… (trimmable, may be empty).
    pub target: String,
    /// Result text chars ÷ 4 (images flat ~1,400).
    pub est_in: TokenCount,
    /// The call errored.
    #[serde(default)]
    pub err: bool,
    /// Launched this subagent (its `agent-<id>` suffix, for click-through).
    #[serde(default)]
    pub sub: Option<String>,
}

/// One assistant turn: generated text + its tool calls, with the observed
/// context change around it.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct LedgerTurn {
    /// Turn number from 0.
    pub i: usize,
    /// Seconds since session start.
    pub dt: Seconds,
    /// Generated text chars ÷ 4.
    pub gen_out: TokenCount,
    /// Tool calls in order.
    pub calls: Vec<LedgerCall>,
    /// Context before this turn's calls (last gateway call at/before `dt`).
    pub pre: TokenCount,
    /// Context on the first gateway call at/after `dt`.
    pub post: TokenCount,
    /// `post - pre`.
    pub delta: TokenCount,
    /// Context shrank >20%: compaction or /clear.
    #[serde(default)]
    pub reset: bool,
}

/// A subagent of this session (from `subagents/agent-*.meta.json`).
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct SubMeta {
    /// `agent-<id>` suffix.
    pub agent: String,
    /// The Task/Agent tool that launched it.
    pub agent_type: String,
    /// Its description.
    #[serde(default)]
    pub description: String,
}

/// `/api/trace-detail`.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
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
    /// The always-on floor split: `listing`, `main_md`, project `memory_md`.
    #[serde(default)]
    pub base_parts: BTreeMap<String, TokenCount>,
    /// Full turn ledger: every tool call and its result size.
    #[serde(default)]
    pub turns: Vec<LedgerTurn>,
    /// Subagents of this session.
    #[serde(default)]
    pub subs: Vec<SubMeta>,
    /// Set when this is a subagent's own ledger (`?sub=<agent>`).
    #[serde(default)]
    pub sub: Option<String>,
    /// Huge transcript: only the tail was ledgered.
    #[serde(default)]
    pub truncated: bool,
    /// Tool results with no matching call (scrolled out of the tail).
    #[serde(default)]
    pub orphan_results: u64,
    /// From the usage log only (another machine; no transcript here).
    #[serde(default)]
    pub thin: bool,
    /// When this response was built.
    pub generated_at: IsoTimestamp,
}
