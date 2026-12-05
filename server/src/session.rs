//! The full session model: every assistant turn (usage deduplicated by message
//! id), every tool call with its result size and duration, every piece of
//! context that entered without a tool (prompts, reminders, hook output), and
//! subagents. On top of it, deterministic metrics: where context came from at
//! each turn, where time went, and when skills were first reached.
//!
//! Context per turn is the model's own `usage` (`input + cache_read +
//! cache_creation`), the real size of what it saw. What entered between two
//! turns is estimated from text length (chars ÷ 4); the difference is kept
//! as `unattributed` instead of being hidden.
//!
//! Tool inputs and results are never held in memory: each call keeps the byte
//! offsets of its lines, and [`call_detail`] reads them back from disk.

use std::collections::{BTreeMap, HashMap};
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Seek as _, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use schemars::JsonSchema;
use serde::Serialize;
use serde_json::Value;
use time::OffsetDateTime;

use crate::types::{CallId, IsoTimestamp, ModelId, ShortSessionId, SkillName, TokenCount};

/// Context below this is too small for a cache miss to matter.
const COLD_MIN: u64 = 10_000;

/// A drop of more than 1/5 between turns is a reset (compaction or clearing).
const RESET_NUM: u64 = 4;
const RESET_DEN: u64 = 5;
/// A rise of at least this many tokens between turns is a spike.
pub const SPIKE_MIN: u64 = 2_000;
/// Waits longer than this count as idle, not as waiting on the user.
const IDLE_CAP_MS: u64 = 30 * 60 * 1000;
/// Flat estimate for an image block.
const IMG_TOKENS: u64 = 1_400;
const TARGET_MAX: usize = 200;
const LABEL_MAX: usize = 120;

// ---------------------------------------------------------------- kinds

/// What a tool does, grouped.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ToolKind {
    /// `Read`.
    Read,
    /// `Grep`, `Glob`, `LS`.
    Search,
    /// `Bash` and shell companions.
    Shell,
    /// `Edit`, `Write`, `NotebookEdit`.
    Edit,
    /// `WebFetch`, `WebSearch`.
    Web,
    /// The `Skill` tool.
    Skill,
    /// `Task` / `Agent`: a subagent.
    Agent,
    /// Any `mcp__*` tool.
    Mcp,
    /// Todo and plan tools.
    Plan,
    /// Anything else.
    Other,
}

impl ToolKind {
    /// Classify a tool name.
    #[must_use]
    pub fn of(tool: &str) -> Self {
        match tool {
            "Read" | "NotebookRead" => Self::Read,
            "Grep" | "Glob" | "LS" => Self::Search,
            "Bash" | "BashOutput" | "KillShell" | "KillBash" | "Monitor" => Self::Shell,
            "Edit" | "Write" | "MultiEdit" | "NotebookEdit" => Self::Edit,
            "WebFetch" | "WebSearch" => Self::Web,
            "Skill" => Self::Skill,
            "Task" | "Agent" => Self::Agent,
            "TodoWrite" | "TaskCreate" | "TaskUpdate" | "TaskList" | "TaskGet" | "ExitPlanMode"
            | "EnterPlanMode" => Self::Plan,
            t if t.starts_with("mcp__") => Self::Mcp,
            _ => Self::Other,
        }
    }
}

/// Where gathered knowledge came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    /// A file in the skills repo, or the `Skill` tool.
    SkillsRepo,
    /// A Claude Code memory file.
    Memory,
    /// Any other file or search on disk.
    Project,
    /// The web.
    Web,
    /// An MCP server.
    Mcp,
    /// Shell command output.
    Shell,
    /// A subagent's report.
    Subagent,
}

/// One knowledge-gathering call: what was looked at.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Knowledge {
    /// Where it came from.
    pub origin: Origin,
    /// The path, URL, pattern, command or tool name.
    pub source: String,
}

/// A context category, for composition bands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    /// User prompts.
    Prompt,
    /// Reminders, attachments, hook output injected by Claude Code.
    Injected,
    /// The model's own earlier text and tool inputs.
    Output,
    /// A compaction summary (context after a reset).
    Summary,
    /// Skill files and `Skill` tool results.
    Skills,
    /// Memory files.
    Memory,
    /// Other `Read` results.
    Read,
    /// Search results.
    Search,
    /// Shell output.
    Shell,
    /// Edit confirmations.
    Edit,
    /// Web results.
    Web,
    /// MCP results.
    Mcp,
    /// Subagent reports.
    Agent,
    /// Plan and todo tools.
    Plan,
    /// Other tool results.
    Other,
}

impl Category {
    fn of_call(kind: ToolKind, knowledge: Option<&Knowledge>) -> Self {
        match knowledge.map(|k| k.origin) {
            Some(Origin::SkillsRepo) => return Self::Skills,
            Some(Origin::Memory) => return Self::Memory,
            _ => {}
        }
        match kind {
            ToolKind::Read => Self::Read,
            ToolKind::Search => Self::Search,
            ToolKind::Shell => Self::Shell,
            ToolKind::Edit => Self::Edit,
            ToolKind::Web => Self::Web,
            ToolKind::Skill => Self::Skills,
            ToolKind::Agent => Self::Agent,
            ToolKind::Mcp => Self::Mcp,
            ToolKind::Plan => Self::Plan,
            ToolKind::Other => Self::Other,
        }
    }
}

/// Context that entered without a tool call.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum InjectionKind {
    /// Something the user typed.
    Prompt,
    /// A `<system-reminder>` or other meta text.
    Reminder,
    /// An attachment line (hook output, file mention, …).
    Attachment,
    /// A compaction summary.
    Summary,
}

// ---------------------------------------------------------------- model

/// Token usage of one model call.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, JsonSchema)]
pub struct TurnUsage {
    /// Uncached input.
    pub input: TokenCount,
    /// Input read from cache.
    pub cache_read: TokenCount,
    /// Input written to cache.
    pub cache_write: TokenCount,
    /// Generated output.
    pub output: TokenCount,
}

impl TurnUsage {
    /// The context the model saw: all input, cached or not.
    #[must_use]
    pub const fn context(&self) -> TokenCount {
        self.input.plus(self.cache_read).plus(self.cache_write)
    }
}

/// What a turn's context rise is made of.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(tag = "source", rename_all = "snake_case")]
pub enum Inflow {
    /// A tool result.
    Call {
        /// The call.
        id: CallId,
        /// Estimated tokens.
        tokens: TokenCount,
    },
    /// An injection.
    Injection {
        /// Index into `injections`.
        idx: usize,
        /// Estimated tokens.
        tokens: TokenCount,
    },
    /// The previous turn's own output, now part of the context.
    Output {
        /// The turn.
        turn: usize,
        /// Estimated tokens.
        tokens: TokenCount,
    },
}

impl Inflow {
    /// Estimated tokens.
    #[must_use]
    pub const fn tokens(&self) -> TokenCount {
        match self {
            Self::Call { tokens, .. }
            | Self::Injection { tokens, .. }
            | Self::Output { tokens, .. } => *tokens,
        }
    }
}

/// One assistant message (one model call).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Turn {
    /// Position in the session.
    pub idx: usize,
    /// When the message was written.
    pub ts: Option<IsoTimestamp>,
    /// The model that answered.
    pub model: ModelId,
    /// Reported usage.
    pub usage: TurnUsage,
    /// `usage.context()`, the context the model saw.
    pub context: TokenCount,
    /// Change from the previous turn's context.
    pub delta: i64,
    /// A drop of more than 20%: compaction or clearing.
    pub reset: bool,
    /// Estimated visible text the model wrote.
    pub out_text: TokenCount,
    /// Estimated thinking the model wrote.
    pub out_thinking: TokenCount,
    /// Tool calls made in this turn.
    pub calls: Vec<CallId>,
    /// Why the model stopped (`end_turn`, `tool_use`, …).
    pub stop: Option<String>,
    /// What entered the context since the previous turn, largest first.
    pub inflow: Vec<Inflow>,
    /// `delta` minus the estimated inflow (estimation error plus unseen parts).
    pub unattributed: i64,
    /// Almost nothing came from cache although the turn before had context:
    /// the whole prompt was read fresh (a cache expiry or a new provider).
    pub cold: bool,
    /// The upstream model a router actually sent this call to, from the
    /// router's request log. `None` when no log was read or no row matched.
    pub routed: Option<ModelId>,
    /// Why the context jumped, for turns that rose by 2k or more.
    pub why: Option<Why>,
}

/// The cause of a context jump.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Why {
    /// New content entered: the estimates explain most of the rise.
    Content,
    /// The router moved the session to another model. Its tokenizer counts
    /// the same context differently and its cache starts cold.
    Switch {
        /// The routed model of the last routed turn before.
        from: ModelId,
        /// The model of this turn.
        to: ModelId,
    },
    /// The prompt was read fresh and the rise is mostly not new content: the
    /// same context counted again, most likely by another provider. Seen when
    /// no router log is available to name it.
    Recount,
}

/// One upstream call from a router's request log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Leg {
    /// The model the router sent the call to.
    pub model: ModelId,
    /// Uncached input.
    pub input: TokenCount,
    /// Read from cache.
    pub cache_read: TokenCount,
    /// Written to cache.
    pub cache_write: TokenCount,
}

/// Fill each turn's routed model from router legs and explain the jumps
/// again. A leg matches a turn when all three input counts are equal; a leg
/// reporting the turn's own (router-facing) model is the router's own row and
/// names nothing.
pub fn route(s: &mut Session, legs: &[Leg]) {
    let mut by: HashMap<(u64, u64, u64), Vec<&ModelId>> = HashMap::new();
    for l in legs {
        by.entry((l.input.get(), l.cache_read.get(), l.cache_write.get()))
            .or_default()
            .push(&l.model);
    }
    for t in &mut s.turns {
        let k = (
            t.usage.input.get(),
            t.usage.cache_read.get(),
            t.usage.cache_write.get(),
        );
        t.routed = by
            .get(&k)
            .and_then(|ms| ms.iter().find(|m| ***m != t.model))
            .map(|m| (*m).clone());
    }
    explain(s);
}

/// Set `why` on every turn that rose by `SPIKE_MIN` or more.
fn explain(s: &mut Session) {
    let min = i64::try_from(SPIKE_MIN).unwrap_or(i64::MAX);
    // Only routed models count as "before": a turn missing from the log
    // still carries the router-facing name, which is not a model at all.
    let mut before: Option<ModelId> = None;
    for t in &mut s.turns {
        t.why = if t.idx == 0 || t.reset || t.delta < min {
            None
        } else if let (Some(to), Some(from)) = (&t.routed, &before)
            && from != to
        {
            Some(Why::Switch {
                from: from.clone(),
                to: to.clone(),
            })
        } else if t.cold && t.unattributed.saturating_mul(2) > t.delta {
            Some(Why::Recount)
        } else {
            Some(Why::Content)
        };
        if t.routed.is_some() {
            before.clone_from(&t.routed);
        }
    }
}

/// One tool call and its result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Call {
    /// The tool-use id.
    pub id: CallId,
    /// The turn that made it.
    pub turn: usize,
    /// Tool name.
    pub tool: String,
    /// Tool group.
    pub kind: ToolKind,
    /// The main argument (path, command, pattern, …), shortened.
    pub target: String,
    /// Estimated tokens of the input.
    pub input_tokens: TokenCount,
    /// Estimated tokens of the result.
    pub result_tokens: TokenCount,
    /// The result was an error.
    pub error: bool,
    /// When the call was written.
    pub started: Option<IsoTimestamp>,
    /// When its result arrived.
    pub finished: Option<IsoTimestamp>,
    /// `finished - started`.
    pub duration_ms: Option<u64>,
    /// What knowledge it gathered, if it gathered any.
    pub knowledge: Option<Knowledge>,
    /// The skill it invoked or read inside.
    pub skill: Option<SkillName>,
    /// For `Task`/`Agent`: the subagent's id.
    pub subagent: Option<String>,
    /// Context band its result counts toward.
    pub category: Category,
    #[serde(skip)]
    at_use: u64,
    #[serde(skip)]
    at_result: Option<u64>,
}

/// Context that entered without a tool.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Injection {
    /// Position in `injections`.
    pub idx: usize,
    /// When it was written.
    pub ts: Option<IsoTimestamp>,
    /// What it is.
    pub kind: InjectionKind,
    /// A short label (first words, or the hook name).
    pub label: String,
    /// Estimated tokens.
    pub tokens: TokenCount,
    /// The first turn that saw it.
    pub before_turn: usize,
    #[serde(skip)]
    at: u64,
}

/// A subagent started from this session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct SubagentRef {
    /// Agent id (`agent-<id>.jsonl`).
    pub agent: String,
    /// The call that started it.
    pub call: Option<CallId>,
    /// Agent type.
    pub agent_type: String,
    /// The description it was given.
    pub description: String,
}

/// One band of the context at a turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Band {
    /// Category.
    pub cat: Category,
    /// Estimated tokens currently in context.
    pub tokens: TokenCount,
}

/// What the context was made of at one turn.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Composition {
    /// The turn.
    pub turn: usize,
    /// Real context size.
    pub context: TokenCount,
    /// System prompt, tools and listing: the context before anything happened.
    pub base: TokenCount,
    /// Estimated bands, largest first.
    pub bands: Vec<Band>,
    /// `context - base - bands`.
    pub unattributed: i64,
}

/// A lane in the time view.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Lane {
    /// The model generating.
    Model,
    /// A tool running.
    Tool,
    /// Waiting for the user.
    User,
    /// A gap longer than the idle cap.
    Idle,
}

/// One interval of time, relative to session start.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Span {
    /// Which lane.
    pub lane: Lane,
    /// Start, ms from session start.
    pub start_ms: u64,
    /// End, ms from session start.
    pub end_ms: u64,
    /// The turn it belongs to.
    pub turn: Option<usize>,
    /// The call it belongs to.
    pub call: Option<CallId>,
}

/// Total time per tool.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct ToolTime {
    /// Tool name.
    pub tool: String,
    /// Calls.
    pub calls: u64,
    /// Summed duration.
    pub ms: u64,
    /// Calls that errored.
    pub errors: u64,
    /// Summed result tokens.
    pub tokens: TokenCount,
}

/// Where the session's time went.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, JsonSchema)]
pub struct TimeBreakdown {
    /// First to last timestamp.
    pub wall_ms: u64,
    /// The model generating.
    pub model_ms: u64,
    /// Tools running (overlap counted once).
    pub tool_ms: u64,
    /// Waiting on the user (gaps under the idle cap).
    pub user_ms: u64,
    /// Gaps over the idle cap.
    pub idle_ms: u64,
    /// Per tool, slowest first.
    pub by_tool: Vec<ToolTime>,
}

/// One skill reached in the session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct SkillTouch {
    /// The skill.
    pub skill: SkillName,
    /// First turn that touched it.
    pub first_turn: usize,
    /// Invoked with the `Skill` tool.
    pub invoked: bool,
    /// Files read inside it.
    pub files: Vec<String>,
    /// Estimated tokens it added.
    pub tokens: TokenCount,
}

/// How the session reached skills.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, JsonSchema)]
pub struct Discovery {
    /// Turns before the first skill was touched (`None`: never).
    pub turns_before_first_skill: Option<usize>,
    /// Milliseconds from the first prompt to the first skill touch.
    pub ms_before_first_skill: Option<u64>,
    /// Tool calls before the first skill touch.
    pub calls_before_first_skill: usize,
    /// Of those, searches and shell commands: looking around.
    pub searches_before_first_skill: usize,
    /// Every skill touched, in order.
    pub touched: Vec<SkillTouch>,
}

/// Deterministic metrics over a session.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, JsonSchema)]
pub struct Metrics {
    /// Largest context any turn saw.
    pub peak_context: TokenCount,
    /// Context of the first turn: system, tools, listing, first prompt.
    pub first_context: TokenCount,
    /// Turns with a reset.
    pub resets: usize,
    /// Turns whose context rose by at least `SPIKE_MIN`, largest first.
    pub spikes: Vec<usize>,
    /// Where time went.
    pub time: TimeBreakdown,
    /// How skills were reached.
    pub discovery: Discovery,
    /// Summed output tokens.
    pub output_tokens: TokenCount,
    /// Summed result tokens of all calls.
    pub result_tokens: TokenCount,
}

/// One transcript, fully parsed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Session {
    /// Short id.
    pub id: ShortSessionId,
    /// The transcript's file stem (full session id, or `agent-<id>`).
    pub stem: String,
    /// The project folder name.
    pub project: String,
    /// First user prompt.
    pub task: String,
    /// First timestamp.
    pub started: Option<IsoTimestamp>,
    /// Last timestamp.
    pub ended: Option<IsoTimestamp>,
    /// Models that answered, in order of first use.
    pub models: Vec<ModelId>,
    /// Every model call.
    pub turns: Vec<Turn>,
    /// Every tool call.
    pub calls: Vec<Call>,
    /// Context that entered without a tool.
    pub injections: Vec<Injection>,
    /// Subagents started.
    pub subagents: Vec<SubagentRef>,
    /// Context composition per turn.
    pub composition: Vec<Composition>,
    /// Time intervals for the lanes view.
    pub spans: Vec<Span>,
    /// Metrics.
    pub metrics: Metrics,
    #[serde(skip)]
    file: PathBuf,
}

impl Session {
    /// The transcript file.
    #[must_use]
    pub fn file(&self) -> &Path {
        &self.file
    }

    /// A call by id.
    #[must_use]
    pub fn call(&self, id: &CallId) -> Option<&Call> {
        self.calls.iter().find(|c| &c.id == id)
    }
}

// ---------------------------------------------------------------- helpers

fn chars(s: &str) -> u64 {
    u64::try_from(s.chars().count()).unwrap_or(u64::MAX)
}

fn est(s: &str) -> TokenCount {
    TokenCount::from_chars(chars(s))
}

fn est_value(v: Option<&Value>) -> TokenCount {
    match v {
        None | Some(Value::Null) => TokenCount::ZERO,
        Some(Value::String(s)) => est(s),
        Some(Value::Array(parts)) => parts.iter().fold(TokenCount::ZERO, |acc, p| {
            let t = match p.get("type").and_then(Value::as_str) {
                Some("text") => est(p.get("text").and_then(Value::as_str).unwrap_or_default()),
                Some("image") => TokenCount::new(IMG_TOKENS),
                Some("tool_reference") => TokenCount::new(20),
                _ => est(&p.to_string()),
            };
            acc.plus(t)
        }),
        Some(other) => est(&other.to_string()),
    }
}

fn short(s: &str, n: usize) -> String {
    let flat: String = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() > n {
        let mut out: String = flat.chars().take(n.saturating_sub(1)).collect();
        out.push('…');
        out
    } else {
        flat
    }
}

fn ts_of(o: &Value) -> Option<IsoTimestamp> {
    o.get("timestamp")
        .and_then(Value::as_str)
        .and_then(|t| IsoTimestamp::parse(t).ok())
}

fn instant(t: Option<&IsoTimestamp>) -> Option<OffsetDateTime> {
    t.and_then(IsoTimestamp::instant)
}

fn ms_between(a: Option<OffsetDateTime>, b: Option<OffsetDateTime>) -> Option<u64> {
    let d = b? - a?;
    u64::try_from(d.whole_milliseconds()).ok()
}

fn signed(a: TokenCount, b: TokenCount) -> i64 {
    let (a, b) = (i128::from(a.get()), i128::from(b.get()));
    i64::try_from(a - b).unwrap_or(0)
}

const SKILLS_MARKER: &str = "/.claude/skills/";

fn origin_of_path(p: &str) -> Origin {
    if p.contains(SKILLS_MARKER) {
        Origin::SkillsRepo
    } else if p.contains("/.claude/projects/") && p.contains("/memory/") {
        Origin::Memory
    } else {
        Origin::Project
    }
}

/// `…/.claude/skills/[library/<domain>/]<skill>/<rest>` → (skill, rest).
fn skill_of_path(p: &str, names: &Names) -> Option<(SkillName, String)> {
    let at = p.find(SKILLS_MARKER)?;
    let mut parts: Vec<&str> = p.get(at + SKILLS_MARKER.len()..)?.split('/').collect();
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

/// Skill names known in the repo, keyed by plain string.
pub type Names = HashMap<String, SkillName>;

fn field<'a>(input: Option<&'a Value>, k: &str) -> Option<&'a str> {
    input
        .and_then(|i| i.get(k))
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
}

fn target_of(tool: &str, input: Option<&Value>) -> String {
    for k in [
        "file_path",
        "notebook_path",
        "url",
        "command",
        "pattern",
        "query",
        "skill",
        "path",
    ] {
        if let Some(v) = field(input, k) {
            return short(v, TARGET_MAX);
        }
    }
    if matches!(ToolKind::of(tool), ToolKind::Agent) {
        return short(field(input, "description").unwrap_or_default(), TARGET_MAX);
    }
    String::new()
}

fn knowledge_of(kind: ToolKind, tool: &str, input: Option<&Value>) -> Option<Knowledge> {
    let k = |origin, source: &str| {
        Some(Knowledge {
            origin,
            source: short(source, TARGET_MAX),
        })
    };
    match kind {
        ToolKind::Read => {
            let p = field(input, "file_path").or_else(|| field(input, "notebook_path"))?;
            k(origin_of_path(p), p)
        }
        ToolKind::Search => {
            let path = field(input, "path").unwrap_or(".");
            let pat = field(input, "pattern").unwrap_or_default();
            k(origin_of_path(path), &format!("{pat} in {path}"))
        }
        ToolKind::Shell if tool == "Bash" => {
            let cmd = field(input, "command")?;
            let origin = if cmd.contains(SKILLS_MARKER) || cmd.contains("~/.claude/skills") {
                Origin::SkillsRepo
            } else {
                Origin::Shell
            };
            k(origin, cmd)
        }
        ToolKind::Web => k(
            Origin::Web,
            field(input, "url").or_else(|| field(input, "query"))?,
        ),
        ToolKind::Mcp => k(Origin::Mcp, tool),
        ToolKind::Skill => k(
            Origin::SkillsRepo,
            field(input, "skill").or_else(|| field(input, "command"))?,
        ),
        ToolKind::Agent => k(
            Origin::Subagent,
            field(input, "description").unwrap_or(tool),
        ),
        _ => None,
    }
}

fn skill_of_call(
    kind: ToolKind,
    input: Option<&Value>,
    names: &Names,
) -> Option<(SkillName, String)> {
    match kind {
        ToolKind::Skill => {
            let s = field(input, "skill").or_else(|| field(input, "command"))?;
            let s = s.trim_start_matches('/');
            names.get(s).map(|n| (n.clone(), String::new()))
        }
        ToolKind::Read => skill_of_path(field(input, "file_path")?, names),
        ToolKind::Search => skill_of_path(field(input, "path")?, names),
        ToolKind::Shell => {
            let cmd = field(input, "command")?;
            let at = cmd.find(SKILLS_MARKER)?;
            let tail: String = cmd
                .get(at..)?
                .chars()
                .take_while(|c| !c.is_whitespace())
                .collect();
            skill_of_path(&tail, names)
        }
        _ => None,
    }
}

fn text_of(content: Option<&Value>) -> String {
    match content {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(parts)) => parts
            .iter()
            .filter(|p| p.get("type").and_then(Value::as_str) == Some("text"))
            .filter_map(|p| p.get("text").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

fn is_meta_text(t: &str) -> bool {
    let t = t.trim_start();
    t.starts_with("<system-reminder>")
        || t.starts_with("<command-")
        || t.starts_with("<local-command")
        || t.starts_with("Caveat:")
        || t.starts_with("[Request interrupted")
}

// ---------------------------------------------------------------- parse

/// Pending context between two turns.
#[derive(Default)]
struct Pending {
    items: Vec<Inflow>,
}

struct Builder<'a> {
    names: &'a Names,
    main: bool,
    s: Session,
    last_msg: Option<String>,
    by_call: HashMap<String, usize>,
    pending: Pending,
    first_ts: Option<IsoTimestamp>,
    last_ts: Option<IsoTimestamp>,
}

impl<'a> Builder<'a> {
    fn new(file: &Path, names: &'a Names, main: bool) -> Self {
        let stem = file
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or_default()
            .to_owned();
        let short_src = stem.strip_prefix("agent-").unwrap_or(&stem);
        let id = short_src
            .get(..8)
            .and_then(|s| ShortSessionId::parse(s.to_ascii_lowercase()).ok());
        let project = file
            .parent()
            .and_then(|p| if main { Some(p) } else { p.parent()?.parent() })
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .unwrap_or_default()
            .to_owned();
        let s = Session {
            id: id.unwrap_or_else(ShortSessionId::zero),
            stem,
            project,
            task: String::new(),
            started: None,
            ended: None,
            models: Vec::new(),
            turns: Vec::new(),
            calls: Vec::new(),
            injections: Vec::new(),
            subagents: Vec::new(),
            composition: Vec::new(),
            spans: Vec::new(),
            metrics: Metrics::default(),
            file: file.to_path_buf(),
        };
        Self {
            names,
            main,
            s,
            last_msg: None,
            by_call: HashMap::new(),
            pending: Pending::default(),
            first_ts: None,
            last_ts: None,
        }
    }

    fn line(&mut self, o: &Value, at: u64) {
        let ts = ts_of(o);
        if ts.is_some() {
            if self.first_ts.is_none() {
                self.first_ts.clone_from(&ts);
            }
            self.last_ts.clone_from(&ts);
        }
        if self.main && o.get("isSidechain").and_then(Value::as_bool) == Some(true) {
            return;
        }
        match o.get("type").and_then(Value::as_str) {
            Some("assistant") => self.assistant(o, ts.as_ref(), at),
            Some("user") => self.user(o, ts, at),
            Some("attachment") => self.attachment(o, ts, at),
            _ => {}
        }
    }

    #[allow(clippy::too_many_lines)] // one flat walk over the content blocks
    fn assistant(&mut self, o: &Value, ts: Option<&IsoTimestamp>, at: u64) {
        let ts = ts.cloned();
        let Some(m) = o.get("message") else { return };
        // Claude Code writes `<synthetic>` messages for API errors and
        // interruptions. No model was called and their usage is all zero, so
        // as turns they would read as a reset to an empty context.
        if m.get("model").and_then(Value::as_str) == Some("<synthetic>") {
            self.last_msg = None;
            return;
        }
        let mid = m
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        // Content blocks of one message are consecutive lines sharing its id.
        // Ids are not unique across a session (OpenAI-compatible providers
        // behind a router number them per process: `chatcmpl-131` recurs), so
        // only the turn just before can continue.
        let continues = !mid.is_empty() && self.last_msg.as_deref() == Some(mid.as_str());
        let idx = if continues && let Some(i) = self.s.turns.len().checked_sub(1) {
            i
        } else {
            let idx = self.s.turns.len();
            let model = m
                .get("model")
                .and_then(Value::as_str)
                .and_then(|x| ModelId::parse(x).ok())
                .unwrap_or_else(ModelId::unknown);
            if !model.as_str().is_empty()
                && !model.as_str().starts_with('<')
                && !self.s.models.contains(&model)
            {
                self.s.models.push(model.clone());
            }
            let inflow = std::mem::take(&mut self.pending.items);
            self.s.turns.push(Turn {
                idx,
                ts: ts.clone(),
                model,
                usage: TurnUsage::default(),
                context: TokenCount::ZERO,
                delta: 0,
                reset: false,
                out_text: TokenCount::ZERO,
                out_thinking: TokenCount::ZERO,
                calls: Vec::new(),
                stop: None,
                inflow,
                unattributed: 0,
                cold: false,
                routed: None,
                why: None,
            });
            idx
        };
        self.last_msg = Some(mid);
        let names = self.names;
        let mut new_calls = Vec::new();
        let Some(turn) = self.s.turns.get_mut(idx) else {
            return;
        };
        if ts.is_some() {
            turn.ts.clone_from(&ts);
        }
        if let Some(u) = m.get("usage") {
            let g = |k: &str| TokenCount::new(u.get(k).and_then(Value::as_u64).unwrap_or(0));
            let nu = TurnUsage {
                input: g("input_tokens"),
                cache_read: g("cache_read_input_tokens"),
                cache_write: g("cache_creation_input_tokens"),
                output: g("output_tokens"),
            };
            // Repeated once per content block; output can grow while streaming.
            turn.usage = TurnUsage {
                output: nu.output.max(turn.usage.output),
                ..nu
            };
        }
        if let Some(stop) = m.get("stop_reason").and_then(Value::as_str) {
            turn.stop = Some(stop.to_owned());
        }
        for c in m
            .get("content")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            match c.get("type").and_then(Value::as_str) {
                Some("text") => {
                    turn.out_text = turn.out_text.plus(est(c
                        .get("text")
                        .and_then(Value::as_str)
                        .unwrap_or_default()));
                }
                Some("thinking") => {
                    turn.out_thinking = turn.out_thinking.plus(est(c
                        .get("thinking")
                        .and_then(Value::as_str)
                        .unwrap_or_default()));
                }
                Some("tool_use") => {
                    let Some(id) = c
                        .get("id")
                        .and_then(Value::as_str)
                        .and_then(|i| CallId::parse(i).ok())
                    else {
                        continue;
                    };
                    let tool = c
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or("?")
                        .to_owned();
                    let input = c.get("input");
                    let kind = ToolKind::of(&tool);
                    let knowledge = knowledge_of(kind, &tool, input);
                    let skill = skill_of_call(kind, input, names).map(|x| x.0);
                    let category = Category::of_call(kind, knowledge.as_ref());
                    turn.calls.push(id.clone());
                    new_calls.push(Call {
                        id,
                        turn: idx,
                        target: target_of(&tool, input),
                        input_tokens: est_value(input),
                        tool,
                        kind,
                        result_tokens: TokenCount::ZERO,
                        error: false,
                        started: ts.clone(),
                        finished: None,
                        duration_ms: None,
                        knowledge,
                        skill,
                        subagent: None,
                        category,
                        at_use: at,
                        at_result: None,
                    });
                }
                _ => {}
            }
        }
        for c in new_calls {
            self.by_call
                .insert(c.id.as_str().to_owned(), self.s.calls.len());
            self.s.calls.push(c);
        }
    }

    fn inject(
        &mut self,
        kind: InjectionKind,
        label: &str,
        tokens: TokenCount,
        ts: Option<IsoTimestamp>,
        at: u64,
    ) {
        if tokens == TokenCount::ZERO {
            return;
        }
        let idx = self.s.injections.len();
        self.s.injections.push(Injection {
            idx,
            ts,
            kind,
            label: short(label, LABEL_MAX),
            tokens,
            before_turn: self.s.turns.len(),
            at,
        });
        self.pending.items.push(Inflow::Injection { idx, tokens });
    }

    fn user(&mut self, o: &Value, ts: Option<IsoTimestamp>, at: u64) {
        let content = o.get("message").and_then(|m| m.get("content"));
        let meta = o.get("isMeta").and_then(Value::as_bool) == Some(true);
        if o.get("isCompactSummary").and_then(Value::as_bool) == Some(true) {
            let t = text_of(content);
            self.inject(
                InjectionKind::Summary,
                "compaction summary",
                est(&t),
                ts,
                at,
            );
            return;
        }
        match content {
            Some(Value::String(t)) => self.prompt_text(t, meta, ts, at),
            Some(Value::Array(parts)) => {
                for p in parts {
                    match p.get("type").and_then(Value::as_str) {
                        Some("tool_result") => self.result(p, ts.as_ref(), at),
                        Some("text") => {
                            let t = p.get("text").and_then(Value::as_str).unwrap_or_default();
                            self.prompt_text(t, meta, ts.clone(), at);
                        }
                        Some("image") => {
                            self.inject(
                                InjectionKind::Prompt,
                                "image",
                                TokenCount::new(IMG_TOKENS),
                                ts.clone(),
                                at,
                            );
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }

    fn prompt_text(&mut self, t: &str, meta: bool, ts: Option<IsoTimestamp>, at: u64) {
        if meta || is_meta_text(t) {
            let label = t
                .trim_start()
                .trim_start_matches("<system-reminder>")
                .trim_start();
            self.inject(InjectionKind::Reminder, label, est(t), ts, at);
        } else {
            if self.s.task.is_empty() {
                self.s.task = short(t, 300);
            }
            self.inject(InjectionKind::Prompt, t, est(t), ts, at);
        }
    }

    fn result(&mut self, p: &Value, ts: Option<&IsoTimestamp>, at: u64) {
        let ts = ts.cloned();
        let Some(id) = p.get("tool_use_id").and_then(Value::as_str) else {
            return;
        };
        let tokens = est_value(p.get("content"));
        let Some(&ci) = self.by_call.get(id) else {
            return;
        };
        let Some(call) = self.s.calls.get_mut(ci) else {
            return;
        };
        call.result_tokens = tokens;
        call.error = p.get("is_error").and_then(Value::as_bool) == Some(true);
        call.finished.clone_from(&ts);
        call.duration_ms = ms_between(instant(call.started.as_ref()), instant(ts.as_ref()));
        call.at_result = Some(at);
        let cid = call.id.clone();
        self.pending.items.push(Inflow::Call { id: cid, tokens });
    }

    fn attachment(&mut self, o: &Value, ts: Option<IsoTimestamp>, at: u64) {
        let Some(a) = o.get("attachment") else { return };
        let kind = a
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or("attachment");
        let content = a
            .get("content")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .or_else(|| {
                // Hook output carries its injected text as JSON in stdout.
                let out = a.get("stdout").and_then(Value::as_str)?;
                let v: Value = serde_json::from_str(out).ok()?;
                v.pointer("/hookSpecificOutput/additionalContext")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
            })
            .unwrap_or_default();
        let name = a
            .get("hookName")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let label = if name.is_empty() {
            kind.to_owned()
        } else {
            format!("{kind}: {name}")
        };
        self.inject(InjectionKind::Attachment, &label, est(&content), ts, at);
    }

    fn finish(mut self) -> Session {
        self.s.started.clone_from(&self.first_ts);
        self.s.ended.clone_from(&self.last_ts);
        if self.s.task.is_empty() {
            "(no prompt text)".clone_into(&mut self.s.task);
        }
        self.add_outputs();
        self.deltas();
        explain(&mut self.s);
        self.compose();
        self.time();
        self.discovery();
        self.s
    }

    /// Each turn's own output (text and tool inputs) is context for the next.
    fn add_outputs(&mut self) {
        let mut outs: Vec<(usize, TokenCount)> = Vec::new();
        for t in &self.s.turns {
            let inputs = self
                .s
                .calls
                .iter()
                .filter(|c| c.turn == t.idx)
                .fold(TokenCount::ZERO, |a, c| a.plus(c.input_tokens));
            outs.push((t.idx, t.out_text.plus(inputs)));
        }
        for (i, tokens) in outs {
            if tokens == TokenCount::ZERO {
                continue;
            }
            if let Some(next) = self.s.turns.get_mut(i + 1) {
                next.inflow.push(Inflow::Output { turn: i, tokens });
            }
        }
    }

    fn deltas(&mut self) {
        let mut prev = TokenCount::ZERO;
        let mut peak = TokenCount::ZERO;
        for t in &mut self.s.turns {
            t.context = t.usage.context();
            t.delta = signed(t.context, prev);
            t.reset = prev.get() > 0
                && t.context.get().saturating_mul(RESET_DEN) < prev.get().saturating_mul(RESET_NUM);
            t.inflow.sort_by_key(|f| std::cmp::Reverse(f.tokens()));
            let sum = t
                .inflow
                .iter()
                .fold(TokenCount::ZERO, |a, f| a.plus(f.tokens()));
            t.unattributed = if t.idx == 0 {
                0
            } else {
                t.delta - signed(sum, TokenCount::ZERO)
            };
            t.cold = t.idx > 0
                && prev.get() > COLD_MIN
                && t.usage.cache_read.get().saturating_mul(20) < t.context.get();
            if t.context > TokenCount::ZERO {
                prev = t.context;
            }
            peak = peak.max(t.context);
        }
        let m = &mut self.s.metrics;
        m.peak_context = peak;
        m.first_context = self.s.turns.first().map_or(TokenCount::ZERO, |t| t.context);
        m.resets = self.s.turns.iter().filter(|t| t.reset).count();
        let mut spikes: Vec<&Turn> = self
            .s
            .turns
            .iter()
            .filter(|t| {
                t.idx > 0 && !t.reset && t.delta >= i64::try_from(SPIKE_MIN).unwrap_or(i64::MAX)
            })
            .collect();
        spikes.sort_by_key(|t| std::cmp::Reverse(t.delta));
        m.spikes = spikes.into_iter().map(|t| t.idx).collect();
        m.output_tokens = self
            .s
            .turns
            .iter()
            .fold(TokenCount::ZERO, |a, t| a.plus(t.usage.output));
        m.result_tokens = self
            .s
            .calls
            .iter()
            .fold(TokenCount::ZERO, |a, c| a.plus(c.result_tokens));
    }

    fn category_of(&self, f: &Inflow) -> Category {
        match f {
            Inflow::Call { id, .. } => self.s.call(id).map_or(Category::Other, |c| c.category),
            Inflow::Injection { idx, .. } => match self.s.injections.get(*idx).map(|i| i.kind) {
                Some(InjectionKind::Prompt) => Category::Prompt,
                Some(InjectionKind::Summary) => Category::Summary,
                _ => Category::Injected,
            },
            Inflow::Output { .. } => Category::Output,
        }
    }

    fn compose(&mut self) {
        let mut bands: BTreeMap<Category, u64> = BTreeMap::new();
        let mut base = TokenCount::ZERO;
        let mut out = Vec::with_capacity(self.s.turns.len());
        for t in &self.s.turns {
            if t.reset {
                bands.clear();
            }
            for f in &t.inflow {
                *bands.entry(self.category_of(f)).or_default() += f.tokens().get();
            }
            let attributed: u64 = bands.values().sum();
            if t.idx == 0 {
                base = TokenCount::new(t.context.get().saturating_sub(attributed));
            }
            if t.reset {
                // After a reset the old content is gone; what remains beyond the
                // base and new inflow is the summary that replaced it.
                let summary = t
                    .context
                    .get()
                    .saturating_sub(base.get())
                    .saturating_sub(attributed);
                *bands.entry(Category::Summary).or_default() += summary;
            }
            let attributed: u64 = bands.values().sum();
            let mut list: Vec<Band> = bands
                .iter()
                .filter(|(_, v)| **v > 0)
                .map(|(c, v)| Band {
                    cat: *c,
                    tokens: TokenCount::new(*v),
                })
                .collect();
            list.sort_by_key(|b| std::cmp::Reverse(b.tokens));
            out.push(Composition {
                turn: t.idx,
                context: t.context,
                base,
                bands: list,
                unattributed: signed(t.context, base.plus(TokenCount::new(attributed))),
            });
        }
        self.s.composition = out;
    }

    #[allow(clippy::too_many_lines)] // lanes, unions and per-tool totals in one pass
    fn time(&mut self) {
        let start = instant(self.first_ts.as_ref());
        let rel = |t: Option<&IsoTimestamp>| ms_between(start, instant(t));
        let mut spans = Vec::new();
        // Model: from the latest input before the turn to the turn's timestamp.
        let mut inputs: Vec<(u64, Option<usize>)> = Vec::new();
        for c in &self.s.calls {
            if let Some(f) = rel(c.finished.as_ref()) {
                inputs.push((f, None));
            }
        }
        for i in &self.s.injections {
            if let Some(f) = rel(i.ts.as_ref()) {
                inputs.push((
                    f,
                    if i.kind == InjectionKind::Prompt {
                        Some(i.idx)
                    } else {
                        None
                    },
                ));
            }
        }
        inputs.sort_by_key(|x| x.0);
        let mut prev_turn_end: Option<u64> = None;
        let mut prev_stop_end = false;
        for t in &self.s.turns {
            let Some(end) = rel(t.ts.as_ref()) else {
                continue;
            };
            let last_in = inputs.iter().rev().find(|x| x.0 <= end).map(|x| x.0);
            let begin = last_in.max(prev_turn_end).unwrap_or(end).min(end);
            spans.push(Span {
                lane: Lane::Model,
                start_ms: begin,
                end_ms: end,
                turn: Some(t.idx),
                call: None,
            });
            // User wait: from a turn that ended the exchange to the next prompt.
            if prev_stop_end
                && let (Some(pe), Some(prompt)) = (
                    prev_turn_end,
                    inputs
                        .iter()
                        .find(|x| x.1.is_some() && x.0 >= prev_turn_end.unwrap_or(0) && x.0 <= end),
                )
            {
                let gap = prompt.0.saturating_sub(pe);
                let lane = if gap > IDLE_CAP_MS {
                    Lane::Idle
                } else {
                    Lane::User
                };
                spans.push(Span {
                    lane,
                    start_ms: pe,
                    end_ms: prompt.0,
                    turn: Some(t.idx),
                    call: None,
                });
            }
            prev_turn_end = Some(end);
            prev_stop_end = t.stop.as_deref() == Some("end_turn");
        }
        for c in &self.s.calls {
            if let (Some(a), Some(b)) = (rel(c.started.as_ref()), rel(c.finished.as_ref())) {
                spans.push(Span {
                    lane: Lane::Tool,
                    start_ms: a,
                    end_ms: b,
                    turn: Some(c.turn),
                    call: Some(c.id.clone()),
                });
            }
        }
        spans.sort_by_key(|s| (s.start_ms, s.end_ms));
        let lane_total = |lane: Lane| -> u64 {
            // Union of intervals in this lane, so parallel tools count once.
            let mut total = 0u64;
            let mut cur: Option<(u64, u64)> = None;
            for s in spans.iter().filter(|s| s.lane == lane) {
                match cur {
                    Some((a, b)) if s.start_ms <= b => cur = Some((a, b.max(s.end_ms))),
                    Some((a, b)) => {
                        total += b - a;
                        cur = Some((s.start_ms, s.end_ms));
                    }
                    None => cur = Some((s.start_ms, s.end_ms)),
                }
            }
            total + cur.map_or(0, |(a, b)| b - a)
        };
        let mut by: BTreeMap<String, ToolTime> = BTreeMap::new();
        for c in &self.s.calls {
            let e = by.entry(c.tool.clone()).or_insert_with(|| ToolTime {
                tool: c.tool.clone(),
                calls: 0,
                ms: 0,
                errors: 0,
                tokens: TokenCount::ZERO,
            });
            e.calls += 1;
            e.ms += c.duration_ms.unwrap_or(0);
            e.errors += u64::from(c.error);
            e.tokens = e.tokens.plus(c.result_tokens);
        }
        let mut by_tool: Vec<ToolTime> = by.into_values().collect();
        by_tool.sort_by_key(|t| std::cmp::Reverse(t.ms));
        self.s.metrics.time = TimeBreakdown {
            wall_ms: ms_between(start, instant(self.last_ts.as_ref())).unwrap_or(0),
            model_ms: lane_total(Lane::Model),
            tool_ms: lane_total(Lane::Tool),
            user_ms: lane_total(Lane::User),
            idle_ms: lane_total(Lane::Idle),
            by_tool,
        };
        self.s.spans = spans;
    }

    fn discovery(&mut self) {
        let mut touched: Vec<SkillTouch> = Vec::new();
        let mut first: Option<(usize, usize)> = None; // (turn, call index)
        for (ci, c) in self.s.calls.iter().enumerate() {
            let Some(skill) = &c.skill else { continue };
            if first.is_none() {
                first = Some((c.turn, ci));
            }
            let file = match c.kind {
                ToolKind::Read => skill_of_call(c.kind, None, self.names).map(|x| x.1),
                _ => None,
            };
            let file = file.or_else(|| {
                c.knowledge
                    .as_ref()
                    .filter(|k| k.origin == Origin::SkillsRepo)
                    .map(|k| {
                        k.source
                            .rsplit(SKILLS_MARKER)
                            .next()
                            .unwrap_or_default()
                            .to_owned()
                    })
            });
            if let Some(t) = touched.iter_mut().find(|t| &t.skill == skill) {
                t.invoked |= c.kind == ToolKind::Skill;
                t.tokens = t.tokens.plus(c.result_tokens);
                if let Some(f) = file.filter(|f| !f.is_empty() && !t.files.contains(f)) {
                    t.files.push(f);
                }
            } else {
                touched.push(SkillTouch {
                    skill: skill.clone(),
                    first_turn: c.turn,
                    invoked: c.kind == ToolKind::Skill,
                    files: file.filter(|f| !f.is_empty()).into_iter().collect(),
                    tokens: c.result_tokens,
                });
            }
        }
        let start = self
            .s
            .injections
            .iter()
            .find(|i| i.kind == InjectionKind::Prompt)
            .and_then(|i| instant(i.ts.as_ref()))
            .or_else(|| instant(self.first_ts.as_ref()));
        let (calls_before, searches_before) = first.map_or((self.s.calls.len(), 0), |(_, ci)| {
            let before = self.s.calls.get(..ci).unwrap_or_default();
            (
                before.len(),
                before
                    .iter()
                    .filter(|c| matches!(c.kind, ToolKind::Search | ToolKind::Shell))
                    .count(),
            )
        });
        self.s.metrics.discovery = Discovery {
            turns_before_first_skill: first.map(|(t, _)| t),
            ms_before_first_skill: first.and_then(|(_, ci)| {
                ms_between(
                    start,
                    instant(self.s.calls.get(ci).and_then(|c| c.started.as_ref())),
                )
            }),
            calls_before_first_skill: calls_before,
            searches_before_first_skill: searches_before,
            touched,
        };
    }
}

/// Parse one transcript. `main` skips subagent lines that a main transcript
/// may carry inline (`isSidechain`); a subagent's own file is parsed whole.
#[must_use]
pub fn parse(file: &Path, names: &Names, main: bool) -> Option<Session> {
    let f = File::open(file).ok()?;
    let mut reader = BufReader::new(f);
    let mut b = Builder::new(file, names, main);
    let mut buf = Vec::new();
    let mut at: u64 = 0;
    loop {
        buf.clear();
        let n = match reader.read_until(b'\n', &mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => u64::try_from(n).unwrap_or(0),
        };
        if let Ok(o) = serde_json::from_slice::<Value>(&buf) {
            b.line(&o, at);
        }
        at += n;
    }
    if main {
        b.s.subagents = subagents(file);
        for sa in &b.s.subagents {
            if let Some(cid) = &sa.call
                && let Some(c) = b.s.calls.iter_mut().find(|c| &c.id == cid)
            {
                c.subagent = Some(sa.agent.clone());
            }
        }
    }
    Some(b.finish())
}

/// `<project>/<session>/subagents/agent-*.meta.json`.
fn subagents(main_file: &Path) -> Vec<SubagentRef> {
    let dir = main_file.with_extension("").join("subagents");
    let mut metas: Vec<PathBuf> = fs::read_dir(&dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.to_str().is_some_and(|s| s.ends_with(".meta.json")))
        .collect();
    metas.sort();
    metas
        .into_iter()
        .filter_map(|mf| {
            let name = mf.file_name()?.to_str()?;
            let agent = name
                .strip_prefix("agent-")?
                .strip_suffix(".meta.json")?
                .to_owned();
            let v: Value = serde_json::from_slice(&fs::read(&mf).ok()?).ok()?;
            let at = |k: &str| {
                v.get(k)
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned()
            };
            Some(SubagentRef {
                call: CallId::parse(at("toolUseId")).ok(),
                agent_type: at("agentType"),
                description: short(&at("description"), LABEL_MAX),
                agent,
            })
        })
        .collect()
}

/// The transcript file of a subagent.
#[must_use]
pub fn subagent_file(main_file: &Path, agent: &str) -> Option<PathBuf> {
    if agent.is_empty()
        || !agent
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return None;
    }
    let p = main_file
        .with_extension("")
        .join("subagents")
        .join(format!("agent-{agent}.jsonl"));
    p.is_file().then_some(p)
}

// ---------------------------------------------------------------- detail

/// A call's full input and result, read back from disk.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct CallDetail {
    /// The call.
    pub id: CallId,
    /// Tool name.
    pub tool: String,
    /// The input, as the model wrote it.
    pub input: Value,
    /// The result as text (images shown as `[image]`), possibly cut.
    pub result: String,
    /// The result was longer than `max_chars` and was cut.
    pub truncated: bool,
}

fn line_at(file: &Path, at: u64) -> Option<Value> {
    let mut f = BufReader::new(File::open(file).ok()?);
    f.seek(SeekFrom::Start(at)).ok()?;
    let mut buf = Vec::new();
    f.read_until(b'\n', &mut buf).ok()?;
    serde_json::from_slice(&buf).ok()
}

fn result_text(content: Option<&Value>) -> String {
    match content {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(parts)) => parts
            .iter()
            .map(|p| match p.get("type").and_then(Value::as_str) {
                Some("text") => p
                    .get("text")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned(),
                Some("image") => "[image]".to_owned(),
                _ => p.to_string(),
            })
            .collect::<Vec<_>>()
            .join("\n"),
        Some(other) => other.to_string(),
        None => String::new(),
    }
}

/// Read one call's input and result from the transcript.
#[must_use]
pub fn call_detail(s: &Session, id: &CallId, max_chars: usize) -> Option<CallDetail> {
    let c = s.call(id)?;
    let call_line = line_at(&s.file, c.at_use)?;
    let input = call_line
        .pointer("/message/content")
        .and_then(Value::as_array)?
        .iter()
        .find(|b| b.get("id").and_then(Value::as_str) == Some(id.as_str()))
        .and_then(|b| b.get("input"))
        .cloned()
        .unwrap_or(Value::Null);
    let result = c
        .at_result
        .and_then(|at| line_at(&s.file, at))
        .and_then(|l| {
            l.pointer("/message/content")?
                .as_array()?
                .iter()
                .find(|b| b.get("tool_use_id").and_then(Value::as_str) == Some(id.as_str()))
                .map(|b| result_text(b.get("content")))
        })
        .unwrap_or_default();
    let truncated = result.chars().count() > max_chars;
    Some(CallDetail {
        id: id.clone(),
        tool: c.tool.clone(),
        input,
        result: if truncated {
            result.chars().take(max_chars).collect()
        } else {
            result
        },
        truncated,
    })
}

/// An injection's full text, read back from disk.
#[must_use]
pub fn injection_text(s: &Session, idx: usize, max_chars: usize) -> Option<String> {
    let i = s.injections.get(idx)?;
    let l = line_at(&s.file, i.at)?;
    let text = if let Some(a) = l.get("attachment") {
        a.get("content")
            .and_then(Value::as_str)
            .filter(|x| !x.is_empty())
            .or_else(|| a.get("stdout").and_then(Value::as_str))
            .unwrap_or_default()
            .to_owned()
    } else {
        text_of(l.pointer("/message/content"))
    };
    Some(text.chars().take(max_chars).collect())
}

// ---------------------------------------------------------------- cache

type Key = (SystemTime, u64);

/// Fully parsed sessions kept in memory at once. A long session parses to
/// tens of MB, so this stays small; summaries are cached separately.
const KEEP_FULL: usize = 8;

/// Parsed sessions, keyed by path and invalidated by mtime + size, least
/// recently used evicted beyond `KEEP_FULL`.
#[derive(Debug, Default)]
pub struct SessionCache {
    map: Mutex<Vec<(PathBuf, Key, Arc<Session>)>>,
}

impl SessionCache {
    /// Parse or reuse. `enrich` runs once on a fresh parse (router legs).
    pub fn get(
        &self,
        file: &Path,
        names: &Names,
        main: bool,
        enrich: &dyn Fn(&mut Session),
    ) -> Option<Arc<Session>> {
        let md = fs::metadata(file).ok()?;
        let key = (md.modified().ok()?, md.len());
        if let Ok(mut m) = self.map.lock()
            && let Some(pos) = m.iter().position(|(p, k, _)| p == file && *k == key)
        {
            let hit = m.remove(pos);
            let s = Arc::clone(&hit.2);
            m.push(hit);
            return Some(s);
        }
        let mut parsed = parse(file, names, main)?;
        enrich(&mut parsed);
        let s = Arc::new(parsed);
        if let Ok(mut m) = self.map.lock() {
            m.retain(|(p, _, _)| p != file);
            m.push((file.to_path_buf(), key, Arc::clone(&s)));
            let over = m.len().saturating_sub(KEEP_FULL);
            m.drain(..over);
        }
        Some(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write as _;

    fn names() -> Names {
        ["deploy-runbook"]
            .into_iter()
            .filter_map(|n| SkillName::parse(n).ok().map(|s| (n.to_owned(), s)))
            .collect()
    }

    fn write(lines: &[&str]) -> PathBuf {
        static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!("sv-session-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let p = dir.join(format!("abcdef12-{n}.jsonl"));
        if let Ok(mut f) = File::create(&p) {
            for l in lines {
                let _ = writeln!(f, "{l}");
            }
        }
        p
    }

    #[test]
    fn dedupes_usage_attributes_inflow_and_detects_skills() {
        let p = write(&[
            r#"{"type":"user","timestamp":"2026-12-01T10:00:00Z","message":{"role":"user","content":"deploy the app please"}}"#,
            r#"{"type":"assistant","timestamp":"2026-12-01T10:00:05Z","message":{"id":"m1","model":"claude-x","usage":{"input_tokens":10,"cache_read_input_tokens":9000,"cache_creation_input_tokens":990,"output_tokens":5},"content":[{"type":"text","text":"Reading the runbook."}]}}"#,
            r#"{"type":"assistant","timestamp":"2026-12-01T10:00:06Z","message":{"id":"m1","model":"claude-x","usage":{"input_tokens":10,"cache_read_input_tokens":9000,"cache_creation_input_tokens":990,"output_tokens":40},"stop_reason":"tool_use","content":[{"type":"tool_use","id":"toolu_1","name":"Read","input":{"file_path":"/home/u/.claude/skills/library/web/deploy-runbook/SKILL.md"}}]}}"#,
            &format!(
                r#"{{"type":"user","timestamp":"2026-12-01T10:00:08Z","message":{{"role":"user","content":[{{"type":"tool_result","tool_use_id":"toolu_1","content":"{}"}}]}}}}"#,
                "x".repeat(16_000)
            ),
            r#"{"type":"assistant","timestamp":"2026-12-01T10:00:20Z","message":{"id":"m2","model":"claude-x","usage":{"input_tokens":5,"cache_read_input_tokens":10000,"cache_creation_input_tokens":4200,"output_tokens":9},"stop_reason":"end_turn","content":[{"type":"text","text":"Done."}]}}"#,
        ]);
        let s = parse(&p, &names(), true);
        let Some(s) = s else {
            return assert!(s.is_some());
        };
        assert_eq!(
            s.turns.len(),
            2,
            "usage repeated per block must collapse into one turn"
        );
        assert_eq!(s.turns.first().map(|t| t.context.get()), Some(10_000));
        assert_eq!(s.turns.get(1).map(|t| t.delta), Some(4_205));
        let call = s.calls.first();
        assert_eq!(call.map(|c| c.result_tokens.get()), Some(4_000));
        assert_eq!(call.and_then(|c| c.duration_ms), Some(2_000));
        assert_eq!(call.map(|c| c.category), Some(Category::Skills));
        assert_eq!(s.metrics.spikes, vec![1]);
        assert_eq!(s.metrics.discovery.turns_before_first_skill, Some(0));
        assert_eq!(
            s.metrics
                .discovery
                .touched
                .first()
                .map(|t| t.skill.as_str()),
            Some("deploy-runbook")
        );
        let detail = s.calls.first().and_then(|c| call_detail(&s, &c.id, 100));
        assert_eq!(detail.as_ref().map(|d| d.truncated), Some(true));
        assert_eq!(s.task, "deploy the app please");
        let _ = fs::remove_file(&p);
    }

    #[test]
    fn synthetic_messages_are_not_turns() {
        let p = write(&[
            r#"{"type":"assistant","timestamp":"2026-12-01T10:00:00Z","message":{"id":"a","model":"claude-x","usage":{"input_tokens":100000},"content":[]}}"#,
            r#"{"type":"assistant","timestamp":"2026-12-01T10:00:30Z","message":{"id":"s","model":"<synthetic>","usage":{"input_tokens":0},"content":[{"type":"text","text":"API Error"}]}}"#,
            r#"{"type":"assistant","timestamp":"2026-12-01T10:01:00Z","message":{"id":"b","model":"claude-x","usage":{"input_tokens":101000},"content":[]}}"#,
        ]);
        let s = parse(&p, &names(), true);
        let Some(s) = s else {
            return assert!(s.is_some());
        };
        assert_eq!(s.turns.len(), 2);
        assert_eq!(s.metrics.resets, 0);
        assert_eq!(s.turns.get(1).map(|t| t.delta), Some(1_000));
        let _ = fs::remove_file(&p);
    }

    #[test]
    fn router_switch_explains_a_cold_jump() {
        let p = write(&[
            r#"{"type":"assistant","timestamp":"2026-12-01T10:00:00Z","message":{"id":"a","model":"auto","usage":{"input_tokens":1000,"cache_read_input_tokens":99000},"content":[]}}"#,
            r#"{"type":"assistant","timestamp":"2026-12-01T10:01:00Z","message":{"id":"b","model":"auto","usage":{"input_tokens":115000,"cache_read_input_tokens":64},"content":[]}}"#,
        ]);
        let s = parse(&p, &names(), true);
        let Some(mut s) = s else {
            return assert!(s.is_some());
        };
        assert!(s.turns.get(1).is_some_and(|t| t.cold));
        assert_eq!(
            s.turns.get(1).and_then(|t| t.why.clone()),
            Some(Why::Recount)
        );
        let leg = |m: &str, i: u64, r: u64| Leg {
            model: ModelId::parse(m).unwrap_or_else(|_| ModelId::unknown()),
            input: TokenCount::new(i),
            cache_read: TokenCount::new(r),
            cache_write: TokenCount::ZERO,
        };
        route(
            &mut s,
            &[
                leg("auto", 1000, 99000),
                leg("ollama/deepseek", 1000, 99000),
                leg("auto", 115_000, 64),
                leg("zai/glm", 115_000, 64),
            ],
        );
        assert_eq!(
            s.turns
                .first()
                .and_then(|t| t.routed.as_ref())
                .map(ModelId::as_str),
            Some("ollama/deepseek")
        );
        let why = s.turns.get(1).and_then(|t| t.why.clone());
        let switch = |f: &str, t: &str| {
            Some(Why::Switch {
                from: ModelId::parse(f).unwrap_or_else(|_| ModelId::unknown()),
                to: ModelId::parse(t).unwrap_or_else(|_| ModelId::unknown()),
            })
        };
        assert_eq!(why, switch("ollama/deepseek", "zai/glm"));
        let _ = fs::remove_file(&p);
    }

    #[test]
    fn reset_is_detected_and_not_a_spike() {
        let p = write(&[
            r#"{"type":"assistant","timestamp":"2026-12-01T10:00:00Z","message":{"id":"a","usage":{"input_tokens":100000},"content":[]}}"#,
            r#"{"type":"assistant","timestamp":"2026-12-01T10:01:00Z","message":{"id":"b","usage":{"input_tokens":30000},"content":[]}}"#,
        ]);
        let Some(s) = parse(&p, &names(), true) else {
            return;
        };
        assert_eq!(s.metrics.resets, 1);
        assert!(s.turns.get(1).is_some_and(|t| t.reset));
        assert_eq!(s.metrics.spikes.len(), 0);
        let _ = fs::remove_file(&p);
    }

    #[test]
    fn tool_kinds() {
        assert_eq!(ToolKind::of("mcp__x__y"), ToolKind::Mcp);
        assert_eq!(ToolKind::of("Grep"), ToolKind::Search);
        assert_eq!(ToolKind::of("Agent"), ToolKind::Agent);
    }
}
