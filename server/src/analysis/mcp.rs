//! The skills-view MCP server: typed tools over skills, traces and the analysis
//! store, gated by scoped tokens.
//!
//! Every tool names exactly one scope. `tools/list` shows only the tools the
//! caller's token allows and `tools/call` refuses the rest as unknown, so an
//! agent cannot even learn the names of tools it may not use. Inputs are
//! closed structs (`deny_unknown_fields`) of validated brands; anything that
//! does not fit is refused before a handler runs. The subject every write is
//! recorded under is the token's, never a field of the input.
//!
//! Trace text is redacted unless the caller holds `traces:read-raw`, a scope
//! agents cannot hold. Evidence must point at a session the run covers and at
//! turns that exist, so a finding cannot cite a trace that does not say what
//! it claims.
//!
//! The protocol is MCP over JSON-RPC 2.0: `initialize`, `ping`,
//! `tools/list`, `tools/call`. It is small enough to implement here rather
//! than pull in a framework, which keeps the dependency surface (and the
//! audit) small.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use schemars::JsonSchema;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::auth::{Claims, Scope};
use super::model::{
    AgentName, Body, BodyPatch, Claim, CommitSha, Evidence, FindingId, FindingKey, FindingStatus,
    FindingType, Note, ProposedFix, Prose, RunId, Severity,
};
use super::redact;
use super::store::{FindingFilter, Store};
use crate::library::Library;
use crate::session::{self, Inflow, Session, Why};
use crate::types::{CallId, ModelId, ShortSessionId, SkillName};

/// The newest protocol revision this server speaks.
pub const PROTOCOL: &str = "2025-06-18";
const MAX_TURNS: usize = 200;
const MAX_CHARS: usize = 100_000;
const DEFAULT_CHARS: usize = 20_000;

/// What the tools read and write.
pub struct Ctx {
    /// Transcripts.
    pub lib: Library,
    /// Skill metadata (`catalog::skills`), refreshed per call.
    pub skills: Box<dyn Fn() -> Vec<crate::api::Skill> + Send + Sync>,
    /// The skills repo (for skill text).
    pub repo: PathBuf,
    /// The analysis store, when configured.
    pub store: Option<Store>,
}

/// A tool failed: shown to the model as an error result, not a protocol error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolError(pub String);

impl<E: std::fmt::Display> From<E> for ToolError {
    fn from(e: E) -> Self {
        Self(e.to_string())
    }
}

type Handler = fn(&Ctx, &Claims, Value) -> Result<Value, ToolError>;

/// One tool.
pub struct Tool {
    /// The name the model calls.
    pub name: &'static str,
    /// The one scope it needs.
    pub scope: Scope,
    /// What it does, for the model.
    pub description: &'static str,
    schema: fn() -> Value,
    call: Handler,
}

fn input_schema<T: JsonSchema>() -> Value {
    let settings = schemars::generate::SchemaSettings::draft2020_12().with(|s| {
        s.inline_subschemas = true;
    });
    let mut v = serde_json::to_value(settings.into_generator().into_root_schema_for::<T>())
        .unwrap_or_else(|_| json!({"type": "object"}));
    if let Some(o) = v.as_object_mut() {
        o.remove("$schema");
        o.remove("title");
    }
    v
}

fn parse<T: DeserializeOwned>(v: Value) -> Result<T, ToolError> {
    serde_json::from_value(v).map_err(|e| ToolError(format!("invalid arguments: {e}")))
}

fn out<T: Serialize>(v: &T) -> Result<Value, ToolError> {
    serde_json::to_value(v).map_err(ToolError::from)
}

fn store(c: &Ctx) -> Result<&Store, ToolError> {
    c.store
        .as_ref()
        .ok_or_else(|| ToolError("no analysis store is configured".to_owned()))
}

fn load(c: &Ctx, id: &ShortSessionId, agent: Option<&str>) -> Result<Arc<Session>, ToolError> {
    match agent {
        Some(a) => c.lib.subagent(id, a),
        None => c.lib.session(id),
    }
    .ok_or_else(|| ToolError(format!("no session {}", id.as_str())))
}

// ---------------------------------------------------------------- inputs

/// Filter the skill list.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct SkillsListIn {
    /// Only this domain (case-insensitive), e.g. `Gradr`.
    domain: Option<String>,
    /// Only skills whose name or description contains this (case-insensitive).
    query: Option<String>,
}

/// One skill.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct SkillGetIn {
    /// The skill's folder name.
    name: SkillName,
}

/// List sessions.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct SessionsIn {
    /// How many, newest first (1–200, default 50).
    limit: Option<usize>,
    /// Only sessions that touched this skill.
    skill: Option<SkillName>,
}

/// One session (or one of its subagents).
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct SessionIn {
    /// The session's 8-hex id.
    id: ShortSessionId,
    /// A subagent id from `session_overview.subagents`, to read that subagent's own transcript.
    agent: Option<String>,
}

/// A range of turns.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct TurnsIn {
    /// The session.
    id: ShortSessionId,
    /// A subagent id, optional.
    agent: Option<String>,
    /// First turn (inclusive).
    from: usize,
    /// Last turn (inclusive); at most 200 turns per call.
    to: usize,
}

/// One turn.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct TurnIn {
    /// The session.
    id: ShortSessionId,
    /// A subagent id, optional.
    agent: Option<String>,
    /// The turn index.
    turn: usize,
}

/// One call's full input and result.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct CallIn {
    /// The session.
    id: ShortSessionId,
    /// A subagent id, optional.
    agent: Option<String>,
    /// The call id.
    call: CallId,
    /// Characters of result to return (1–100000, default 20000).
    max_chars: Option<usize>,
    /// Unredacted text. Needs `traces:read-raw` (user only).
    raw: Option<bool>,
}

/// One injected text.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct InjectionIn {
    /// The session.
    id: ShortSessionId,
    /// The injection index.
    idx: usize,
    /// Characters to return (1–100000, default 20000).
    max_chars: Option<usize>,
    /// Unredacted text. Needs `traces:read-raw` (user only).
    raw: Option<bool>,
}

/// Search a session's calls.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct SearchIn {
    /// The session.
    id: ShortSessionId,
    /// A subagent id, optional.
    agent: Option<String>,
    /// Case-insensitive substring of the tool name or target.
    query: String,
    /// At most this many matches (default 50, max 500).
    limit: Option<usize>,
}

/// Filter findings.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct FindingsIn {
    /// Only this status.
    status: Option<FindingStatus>,
    /// Only findings with evidence from this session.
    trace: Option<ShortSessionId>,
    /// Only findings naming this skill.
    skill: Option<SkillName>,
    /// At most this many (default 100).
    limit: Option<usize>,
}

/// One finding.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct FindingIn {
    /// The finding id.
    id: FindingId,
}

/// List runs.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct RunsIn {
    /// At most this many, newest first (default 50).
    limit: Option<usize>,
}

/// One run.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct RunIn {
    /// The run id.
    id: RunId,
}

/// One agent's calibration.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct AgentIn {
    /// The agent.
    agent: AgentName,
}

/// Open a run.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct RunOpenIn {
    /// The agent (must match the token's subject for agents).
    agent: AgentName,
    /// The sessions this run analyses (1–50). Evidence may cite only these.
    sessions: Vec<ShortSessionId>,
    /// The model the harness asked for.
    model: Option<ModelId>,
}

/// Note in the run log.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct RunNoteIn {
    /// Your open run.
    run: RunId,
    /// The note (1–2000 characters).
    text: Note,
}

/// Close a run.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct RunCloseIn {
    /// Your open run.
    run: RunId,
    /// What the run found, for the run log (1–8000 characters).
    summary: Prose,
}

/// A new finding's claim. Its status is not settable here: new findings are open.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct BodyIn {
    /// The kind of problem.
    #[serde(rename = "type")]
    kind: FindingType,
    /// How much it matters.
    severity: Severity,
    /// Skills it concerns (may be empty).
    skills: Vec<SkillName>,
    /// One line, at most 300 characters.
    claim: Claim,
    /// The reasoning from the evidence.
    why: Prose,
    /// What to change.
    proposed_fix: ProposedFix,
}

/// Create a finding.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct FindingCreateIn {
    /// Your open run.
    run: RunId,
    /// Stable identity: the same problem in another run should get the same
    /// key, which merges the evidence into the existing finding.
    key: FindingKey,
    /// The claim.
    body: BodyIn,
    /// 1–20 pieces of evidence, each from a session your run covers.
    evidence: Vec<Evidence>,
}

/// Edit a finding's body.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct FindingUpdateIn {
    /// Your open run.
    run: RunId,
    /// The finding.
    id: FindingId,
    /// The fields to change.
    patch: BodyPatch,
}

/// Add evidence.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct FindingEvidenceIn {
    /// Your open run.
    run: RunId,
    /// The finding.
    id: FindingId,
    /// 1–20 pieces of evidence, each from a session your run covers.
    evidence: Vec<Evidence>,
}

/// Change status.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct FindingStatusIn {
    /// Your open run.
    run: RunId,
    /// The finding.
    id: FindingId,
    /// The new status.
    status: FindingStatus,
    /// The fixing commit; required for `fixed`.
    fix_commit: Option<CommitSha>,
}

/// A calibration note.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct CalibrateIn {
    /// The agent judged.
    agent: AgentName,
    /// The finding it is about, if any.
    finding: Option<FindingId>,
    /// The judgement.
    text: Note,
}

// ---------------------------------------------------------------- outputs

#[derive(Serialize)]
struct SkillRow<'a> {
    name: &'a str,
    kind: &'a crate::api::Kind,
    domain: &'a str,
    tier: &'a crate::api::Tier,
    description: &'a str,
    lines: u64,
    references: usize,
    xrefs: Vec<&'a str>,
    uses: u64,
    last_used: Option<&'a str>,
}

#[derive(Serialize)]
struct CallRow {
    id: String,
    tool: String,
    kind: session::ToolKind,
    target: String,
    skill: Option<String>,
    result_tokens: u64,
    duration_ms: Option<u64>,
    error: bool,
    subagent: Option<String>,
}

#[derive(Serialize)]
struct TurnRow {
    idx: usize,
    ts: Option<String>,
    model: String,
    context: u64,
    delta: i64,
    cold: bool,
    reset: bool,
    why: Option<Why>,
    unattributed: i64,
    stop: Option<String>,
    output_tokens: u64,
    calls: Vec<CallRow>,
}

fn call_row(c: &session::Call) -> CallRow {
    CallRow {
        id: c.id.as_str().to_owned(),
        tool: c.tool.clone(),
        kind: c.kind,
        target: redact::text(&c.target),
        skill: c.skill.as_ref().map(|s| s.as_str().to_owned()),
        result_tokens: c.result_tokens.get(),
        duration_ms: c.duration_ms,
        error: c.error,
        subagent: c.subagent.clone(),
    }
}

fn turn_row(s: &Session, t: &session::Turn) -> TurnRow {
    TurnRow {
        idx: t.idx,
        ts: t.ts.as_ref().map(|x| x.as_str().to_owned()),
        model: t.routed.as_ref().unwrap_or(&t.model).as_str().to_owned(),
        context: t.context.get(),
        delta: t.delta,
        cold: t.cold,
        reset: t.reset,
        why: t.why.clone(),
        unattributed: t.unattributed,
        stop: t.stop.clone(),
        output_tokens: t.usage.output.get(),
        calls: s
            .calls
            .iter()
            .filter(|c| c.turn == t.idx)
            .map(call_row)
            .collect(),
    }
}

fn inflow_row(s: &Session, f: &Inflow) -> Value {
    match f {
        Inflow::Call { id, tokens } => {
            let c = s.calls.iter().find(|c| &c.id == id);
            json!({
                "source": "call", "tokens": tokens.get(), "call": id.as_str(),
                "tool": c.map(|c| c.tool.clone()),
                "target": c.map(|c| redact::text(&c.target)),
            })
        }
        Inflow::Injection { idx, tokens } => {
            let i = s.injections.get(*idx);
            json!({
                "source": "injection", "tokens": tokens.get(), "idx": idx,
                "kind": i.map(|i| i.kind),
                "label": i.map(|i| redact::text(&i.label)),
            })
        }
        Inflow::Output { turn, tokens } => {
            json!({"source": "output", "tokens": tokens.get(), "turn": turn})
        }
    }
}

// ---------------------------------------------------------------- handlers

fn skills_list(c: &Ctx, _: &Claims, a: Value) -> Result<Value, ToolError> {
    let a: SkillsListIn = parse(a)?;
    let q = a.query.map(|q| q.to_lowercase());
    let all = (c.skills)();
    let rows: Vec<SkillRow<'_>> = all
        .iter()
        .filter(|s| {
            a.domain
                .as_ref()
                .is_none_or(|d| s.domain.as_str().eq_ignore_ascii_case(d))
        })
        .filter(|s| {
            q.as_ref().is_none_or(|q| {
                s.name.as_str().contains(q.as_str())
                    || s.description.to_lowercase().contains(q.as_str())
            })
        })
        .map(|s| SkillRow {
            name: s.name.as_str(),
            kind: &s.kind,
            domain: s.domain.as_str(),
            tier: &s.tier,
            description: &s.description,
            lines: s.lines.get(),
            references: s.references.len(),
            xrefs: s.xrefs.iter().map(SkillName::as_str).collect(),
            uses: s.usage.total.get(),
            last_used: s
                .usage
                .last
                .as_ref()
                .map(crate::types::IsoTimestamp::as_str),
        })
        .collect();
    Ok(json!({"count": rows.len(), "skills": rows}))
}

fn skill_get(c: &Ctx, _: &Claims, a: Value) -> Result<Value, ToolError> {
    let a: SkillGetIn = parse(a)?;
    let all = (c.skills)();
    let s = all
        .iter()
        .find(|s| s.name == a.name)
        .ok_or_else(|| ToolError(format!("no skill {}", a.name.as_str())))?;
    // The path comes from the catalog (validated RelPath), never from input.
    let text = std::fs::read_to_string(c.repo.join(s.path.as_str())).unwrap_or_default();
    Ok(json!({
        "name": s.name.as_str(), "domain": s.domain.as_str(), "kind": s.kind,
        "description": s.description, "path": s.path.as_str(),
        "references": s.references.iter().map(crate::types::FileName::as_str).collect::<Vec<_>>(),
        "text": redact::text(&text),
    }))
}

fn sessions_list(c: &Ctx, _: &Claims, a: Value) -> Result<Value, ToolError> {
    let a: SessionsIn = parse(a)?;
    let limit = a.limit.unwrap_or(50).clamp(1, 200);
    let rows: Vec<Value> = c
        .lib
        .summaries(limit)
        .into_iter()
        .filter(|s| a.skill.as_ref().is_none_or(|k| s.skills.contains(k)))
        .map(|s| {
            json!({
                "id": s.id.as_str(), "project": redact::text(&s.project), "task": redact::text(&s.task),
                "started": s.started.as_ref().map(crate::types::IsoTimestamp::as_str),
                "turns": s.turns, "calls": s.calls, "subagents": s.subagents,
                "peak_context": s.peak_context.get(), "spikes": s.spikes, "resets": s.resets,
                "active_ms": s.active_ms, "wall_ms": s.wall_ms,
                "turns_before_first_skill": s.turns_before_first_skill,
                "skills": s.skills.iter().map(SkillName::as_str).collect::<Vec<_>>(),
            })
        })
        .collect();
    Ok(json!({"count": rows.len(), "sessions": rows}))
}

fn session_overview(c: &Ctx, _: &Claims, a: Value) -> Result<Value, ToolError> {
    let a: SessionIn = parse(a)?;
    let s = load(c, &a.id, a.agent.as_deref())?;
    let m = &s.metrics;
    let mut routed: BTreeMap<String, usize> = BTreeMap::new();
    for t in &s.turns {
        *routed
            .entry(t.routed.as_ref().unwrap_or(&t.model).as_str().to_owned())
            .or_default() += 1;
    }
    let spikes: Vec<Value> = m
        .spikes
        .iter()
        .take(25)
        .filter_map(|i| s.turns.get(*i))
        .map(|t| {
            json!({
                "turn": t.idx, "delta": t.delta, "context": t.context.get(), "why": t.why,
                "cold": t.cold, "unattributed": t.unattributed,
                "top_inflow": t.inflow.iter().take(3).map(|f| inflow_row(&s, f)).collect::<Vec<_>>(),
            })
        })
        .collect();
    let mut slowest: Vec<&session::Call> =
        s.calls.iter().filter(|c| c.duration_ms.is_some()).collect();
    slowest.sort_by_key(|c| std::cmp::Reverse(c.duration_ms));
    Ok(json!({
        "id": s.id.as_str(), "project": redact::text(&s.project), "task": redact::text(&s.task),
        "started": s.started.as_ref().map(crate::types::IsoTimestamp::as_str),
        "ended": s.ended.as_ref().map(crate::types::IsoTimestamp::as_str),
        "turns": s.turns.len(), "calls": s.calls.len(), "injections": s.injections.len(),
        "models_by_turns": routed,
        "router_log": s.turns.iter().any(|t| t.routed.is_some()),
        "router_log_note": if s.turns.iter().any(|t| t.routed.is_some()) {
            "models_by_turns are the upstream models the router used"
        } else {
            "no router log was available: models_by_turns shows only the name the session asked for, so a model switch cannot be ruled out; a cold re-count may be a switch"
        },
        "peak_context": m.peak_context.get(), "first_context": m.first_context.get(),
        "resets": m.resets, "spike_count": m.spikes.len(), "cold_turns": s.turns.iter().filter(|t| t.cold).count(),
        "output_tokens": m.output_tokens.get(), "tool_result_tokens": m.result_tokens.get(),
        "time": m.time, "discovery": m.discovery, "biggest_jumps": spikes,
        "slowest_calls": slowest.into_iter().take(15).map(call_row).collect::<Vec<_>>(),
        "subagents": s.subagents.iter().map(|x| json!({
            "agent": x.agent, "type": x.agent_type, "description": redact::text(&x.description),
            "call": x.call.as_ref().map(CallId::as_str),
        })).collect::<Vec<_>>(),
    }))
}

fn session_turns(c: &Ctx, _: &Claims, a: Value) -> Result<Value, ToolError> {
    let a: TurnsIn = parse(a)?;
    if a.to < a.from || a.to - a.from >= MAX_TURNS {
        return Err(ToolError(format!(
            "from..to must be ascending and span at most {MAX_TURNS} turns"
        )));
    }
    let s = load(c, &a.id, a.agent.as_deref())?;
    let rows: Vec<TurnRow> = s
        .turns
        .iter()
        .filter(|t| t.idx >= a.from && t.idx <= a.to)
        .map(|t| turn_row(&s, t))
        .collect();
    Ok(json!({"total_turns": s.turns.len(), "turns": rows}))
}

fn turn_detail(c: &Ctx, _: &Claims, a: Value) -> Result<Value, ToolError> {
    let a: TurnIn = parse(a)?;
    let s = load(c, &a.id, a.agent.as_deref())?;
    let t = s.turns.get(a.turn).ok_or_else(|| {
        ToolError(format!(
            "no turn {} (session has {})",
            a.turn,
            s.turns.len()
        ))
    })?;
    Ok(json!({
        "turn": turn_row(&s, t),
        "usage": t.usage,
        "inflow": t.inflow.iter().map(|f| inflow_row(&s, f)).collect::<Vec<_>>(),
        "composition": s.composition.get(a.turn),
    }))
}

fn raw_allowed(cl: &Claims, raw: Option<bool>) -> Result<bool, ToolError> {
    let raw = raw.unwrap_or(false);
    if raw && !cl.has(Scope::TracesReadRaw) {
        return Err(ToolError("raw text needs traces:read-raw".to_owned()));
    }
    Ok(raw)
}

fn call_get(c: &Ctx, cl: &Claims, a: Value) -> Result<Value, ToolError> {
    let a: CallIn = parse(a)?;
    let raw = raw_allowed(cl, a.raw)?;
    let max = a.max_chars.unwrap_or(DEFAULT_CHARS).clamp(1, MAX_CHARS);
    let s = load(c, &a.id, a.agent.as_deref())?;
    let d = session::call_detail(&s, &a.call, max)
        .ok_or_else(|| ToolError(format!("no call {}", a.call.as_str())))?;
    let (input, result) = if raw {
        (d.input.clone(), d.result.clone())
    } else {
        (redact::json(&d.input), redact::text(&d.result))
    };
    Ok(json!({
        "id": d.id.as_str(), "tool": d.tool, "input": input, "result": result,
        "truncated": d.truncated, "redacted": !raw,
    }))
}

fn injection_get(c: &Ctx, cl: &Claims, a: Value) -> Result<Value, ToolError> {
    let a: InjectionIn = parse(a)?;
    let raw = raw_allowed(cl, a.raw)?;
    let max = a.max_chars.unwrap_or(DEFAULT_CHARS).clamp(1, MAX_CHARS);
    let s = load(c, &a.id, None)?;
    let i = s
        .injections
        .get(a.idx)
        .ok_or_else(|| ToolError(format!("no injection {}", a.idx)))?;
    let text = session::injection_text(&s, a.idx, max).unwrap_or_default();
    Ok(json!({
        "idx": a.idx, "kind": i.kind, "label": redact::text(&i.label), "tokens": i.tokens.get(),
        "before_turn": i.before_turn,
        "text": if raw { text } else { redact::text(&text) }, "redacted": !raw,
    }))
}

fn session_search(c: &Ctx, _: &Claims, a: Value) -> Result<Value, ToolError> {
    let a: SearchIn = parse(a)?;
    let q = a.query.to_lowercase();
    if q.is_empty() || q.chars().count() > 200 {
        return Err(ToolError("query must be 1–200 characters".to_owned()));
    }
    let s = load(c, &a.id, a.agent.as_deref())?;
    let limit = a.limit.unwrap_or(50).clamp(1, 500);
    let hits: Vec<Value> = s
        .calls
        .iter()
        .filter(|x| x.tool.to_lowercase().contains(&q) || x.target.to_lowercase().contains(&q))
        .take(limit)
        .map(|x| json!({"turn": x.turn, "call": call_row(x)}))
        .collect();
    Ok(json!({"count": hits.len(), "hits": hits}))
}

fn findings_list(c: &Ctx, _: &Claims, a: Value) -> Result<Value, ToolError> {
    let a: FindingsIn = parse(a)?;
    let f = FindingFilter {
        status: a.status,
        trace: a.trace,
        skill: a.skill,
    };
    let list: Vec<_> = store(c)?
        .findings(&f)
        .into_iter()
        .take(a.limit.unwrap_or(100).clamp(1, 1000))
        .collect();
    Ok(json!({"count": list.len(), "findings": list}))
}

fn finding_get(c: &Ctx, _: &Claims, a: Value) -> Result<Value, ToolError> {
    let a: FindingIn = parse(a)?;
    out(&store(c)?.finding(&a.id)?)
}

fn runs_list(c: &Ctx, _: &Claims, a: Value) -> Result<Value, ToolError> {
    let a: RunsIn = parse(a)?;
    let runs = store(c)?.runs(a.limit.unwrap_or(50).clamp(1, 500));
    Ok(json!({"count": runs.len(), "runs": runs}))
}

fn run_get(c: &Ctx, _: &Claims, a: Value) -> Result<Value, ToolError> {
    let a: RunIn = parse(a)?;
    out(&store(c)?.run(&a.id)?)
}

fn calibration_get(c: &Ctx, _: &Claims, a: Value) -> Result<Value, ToolError> {
    let a: AgentIn = parse(a)?;
    Ok(json!({"agent": a.agent.as_str(), "notes": store(c)?.calibration(&a.agent)}))
}

fn run_open(c: &Ctx, cl: &Claims, a: Value) -> Result<Value, ToolError> {
    let a: RunOpenIn = parse(a)?;
    for id in &a.sessions {
        if c.lib.find(id).is_none() {
            return Err(ToolError(format!("no session {}", id.as_str())));
        }
    }
    out(&store(c)?.open_run(&cl.sub, &a.agent, a.sessions, a.model)?)
}

fn run_note(c: &Ctx, cl: &Claims, a: Value) -> Result<Value, ToolError> {
    let a: RunNoteIn = parse(a)?;
    store(c)?.note(&cl.sub, &a.run, a.text)?;
    Ok(json!({"ok": true}))
}

fn run_close(c: &Ctx, cl: &Claims, a: Value) -> Result<Value, ToolError> {
    let a: RunCloseIn = parse(a)?;
    let r = store(c)?.close_run(&cl.sub, &a.run, a.summary)?;
    Ok(
        json!({"run": r.id.as_str(), "commit": r.commit.as_ref().map(CommitSha::as_str), "writes": r.writes.len()}),
    )
}

/// Evidence must cite sessions the run covers, at turns that exist.
fn check_evidence(c: &Ctx, run: &RunId, ev: &[Evidence]) -> Result<(), ToolError> {
    if ev.is_empty() {
        return Err(ToolError(
            "at least one piece of evidence is required".to_owned(),
        ));
    }
    let r = store(c)?.run(run)?;
    for e in ev {
        if !r.subject.contains(&e.trace) {
            return Err(ToolError(format!(
                "evidence cites {}, which run {} does not cover",
                e.trace.as_str(),
                run.as_str()
            )));
        }
        let s = load(c, &e.trace, None)?;
        if let Some(bad) = e.steps.iter().find(|i| **i >= s.turns.len()) {
            return Err(ToolError(format!(
                "turn {bad} does not exist in {} ({} turns)",
                e.trace.as_str(),
                s.turns.len()
            )));
        }
    }
    Ok(())
}

fn finding_create(c: &Ctx, cl: &Claims, a: Value) -> Result<Value, ToolError> {
    let a: FindingCreateIn = parse(a)?;
    check_evidence(c, &a.run, &a.evidence)?;
    let b = a.body;
    let body = Body {
        kind: b.kind,
        severity: b.severity,
        skills: b.skills,
        claim: b.claim,
        why: b.why,
        proposed_fix: b.proposed_fix,
        status: FindingStatus::Open,
    };
    let (f, new) = store(c)?.create_finding(&cl.sub, &a.run, a.key, body, a.evidence)?;
    Ok(json!({"id": f.meta.id.as_str(), "created": new, "evidence": f.evidence.len()}))
}

fn finding_update(c: &Ctx, cl: &Claims, a: Value) -> Result<Value, ToolError> {
    let a: FindingUpdateIn = parse(a)?;
    let f = store(c)?.update_body(&cl.sub, &a.run, &a.id, a.patch)?;
    Ok(json!({"id": f.meta.id.as_str(), "history": f.meta.history.len()}))
}

fn finding_add_evidence(c: &Ctx, cl: &Claims, a: Value) -> Result<Value, ToolError> {
    let a: FindingEvidenceIn = parse(a)?;
    check_evidence(c, &a.run, &a.evidence)?;
    let f = store(c)?.add_evidence(&cl.sub, &a.run, &a.id, a.evidence)?;
    Ok(json!({"id": f.meta.id.as_str(), "evidence": f.evidence.len()}))
}

fn finding_set_status(c: &Ctx, cl: &Claims, a: Value) -> Result<Value, ToolError> {
    let a: FindingStatusIn = parse(a)?;
    let f = store(c)?.set_status(&cl.sub, &a.run, &a.id, a.status, a.fix_commit)?;
    Ok(json!({"id": f.meta.id.as_str(), "status": f.body.status}))
}

fn calibrate(c: &Ctx, cl: &Claims, a: Value) -> Result<Value, ToolError> {
    let a: CalibrateIn = parse(a)?;
    store(c)?.calibrate(&cl.sub, &a.agent, a.finding, a.text)?;
    Ok(json!({"ok": true}))
}

macro_rules! tool {
    ($name:ident, $scope:expr, $input:ty, $desc:expr) => {
        Tool {
            name: stringify!($name),
            scope: $scope,
            description: $desc,
            schema: input_schema::<$input>,
            call: $name,
        }
    };
}

/// Every tool, in the order `tools/list` shows them.
#[must_use]
#[allow(clippy::too_many_lines)]
pub fn tools() -> Vec<Tool> {
    use Scope::{
        AnalysisRead, CalibrationWrite, FindingsStatus, FindingsWrite, RunlogWrite, SkillsRead,
        TracesRead,
    };
    vec![
        tool!(
            skills_list,
            SkillsRead,
            SkillsListIn,
            "Every skill in the library with its description, domain, kind, size, cross-references and use count. Load this first when judging whether a session should have found a skill: the description is what the session's model saw when choosing."
        ),
        tool!(
            skill_get,
            SkillsRead,
            SkillGetIn,
            "One skill's full SKILL.md text (redacted) and its reference files."
        ),
        tool!(
            sessions_list,
            TracesRead,
            SessionsIn,
            "Recent sessions, newest first, with size, time, spikes and skills touched."
        ),
        tool!(
            session_overview,
            TracesRead,
            SessionIn,
            "One session's metrics: models used per turn (as routed when `router_log` is true; otherwise unknown), peak and first context, the biggest context jumps with their cause (`why`: content, switch = router changed model and re-counted the context, recount = cold cache re-count), time breakdown per tool, skill discovery (turns and searches before the first skill), slowest calls and subagents."
        ),
        tool!(
            session_turns,
            TracesRead,
            TurnsIn,
            "Turns from..to (at most 200): context, delta, model, cold cache, jump cause and every call with its target, result size, duration and error flag."
        ),
        tool!(
            turn_detail,
            TracesRead,
            TurnIn,
            "One turn: what entered the context since the turn before (calls, injected text, model output) largest first, and the estimated composition of its context."
        ),
        tool!(
            call_get,
            TracesRead,
            CallIn,
            "One call's full input and result, redacted (home paths, emails, secrets)."
        ),
        tool!(
            injection_get,
            TracesRead,
            InjectionIn,
            "One injected text (reminder, hook output, skill listing, prompt, summary), redacted."
        ),
        tool!(
            session_search,
            TracesRead,
            SearchIn,
            "Calls in a session whose tool or target contains a string; use to find when a file, command or skill was first reached."
        ),
        tool!(
            findings_list,
            AnalysisRead,
            FindingsIn,
            "Findings in the store, most severe first, optionally filtered by status, session or skill. Check before creating one: the same problem should reuse its key."
        ),
        tool!(
            finding_get,
            AnalysisRead,
            FindingIn,
            "One finding with its provenance, history and evidence."
        ),
        tool!(
            runs_list,
            AnalysisRead,
            RunsIn,
            "Runs, newest first, with their notes, writes and summaries."
        ),
        tool!(run_get, AnalysisRead, RunIn, "One run."),
        tool!(
            calibration_get,
            AnalysisRead,
            AgentIn,
            "The user's calibration notes on an agent's past findings: read before writing to avoid repeating judged mistakes."
        ),
        tool!(
            run_open,
            RunlogWrite,
            RunOpenIn,
            "Open a run over the sessions you will analyse. Every write needs an open run you own; evidence may cite only these sessions."
        ),
        tool!(
            run_note,
            RunlogWrite,
            RunNoteIn,
            "Add a note to your run's log."
        ),
        tool!(
            run_close,
            RunlogWrite,
            RunCloseIn,
            "Close your run with a summary; everything it wrote is committed as one signed commit."
        ),
        tool!(
            finding_create,
            FindingsWrite,
            FindingCreateIn,
            "Create a finding, or add evidence to the existing one with the same key. New findings are always open. Evidence must point at turns that exist in sessions your run covers; quote metrics exactly as the tools reported them."
        ),
        tool!(
            finding_update,
            FindingsWrite,
            FindingUpdateIn,
            "Change a finding's severity, skills, claim, reasoning or proposed fix; the old values are kept in its history."
        ),
        tool!(
            finding_add_evidence,
            FindingsWrite,
            FindingEvidenceIn,
            "Append evidence to a finding (append-only)."
        ),
        tool!(
            finding_set_status,
            FindingsStatus,
            FindingStatusIn,
            "Set a finding's status (accepted, rejected, duplicate, fixed with fix_commit, open)."
        ),
        tool!(
            calibrate,
            CalibrationWrite,
            CalibrateIn,
            "Record a judgement on an agent's output (user only)."
        ),
    ]
}

// ---------------------------------------------------------------- protocol

/// A JSON-RPC request or notification.
#[derive(Debug, Deserialize)]
pub struct Request {
    /// Absent for notifications.
    #[serde(default)]
    pub id: Option<Value>,
    /// The method.
    pub method: String,
    /// Its params.
    #[serde(default)]
    pub params: Value,
}

fn rpc_error(id: &Value, code: i64, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

/// The server for one verified caller.
pub struct Server {
    ctx: Arc<Ctx>,
    claims: Claims,
    tools: Arc<Vec<Tool>>,
}

impl Server {
    /// A server acting for `claims`.
    #[must_use]
    pub fn new(ctx: Arc<Ctx>, claims: Claims, tools: Arc<Vec<Tool>>) -> Self {
        Self { ctx, claims, tools }
    }

    fn visible(&self) -> impl Iterator<Item = &Tool> {
        self.tools.iter().filter(|t| self.claims.has(t.scope))
    }

    /// The tool names this caller can see.
    #[must_use]
    pub fn visible_names(&self) -> Vec<&'static str> {
        self.visible().map(|t| t.name).collect()
    }

    /// Answer one message; `None` for notifications.
    #[must_use]
    pub fn handle(&self, req: &Request) -> Option<Value> {
        let id = req.id.clone()?;
        Some(match req.method.as_str() {
            "initialize" => {
                let asked = req
                    .params
                    .get("protocolVersion")
                    .and_then(Value::as_str)
                    .unwrap_or(PROTOCOL);
                json!({"jsonrpc": "2.0", "id": id, "result": {
                    "protocolVersion": asked,
                    "capabilities": {"tools": {"listChanged": false}},
                    "serverInfo": {"name": "skills-view-mcp", "version": env!("CARGO_PKG_VERSION")},
                    "instructions": format!(
                        "Deterministic tools over the skills library, Claude Code session traces and the analysis store. You are {} with scopes: {}. Trace text is redacted.",
                        self.claims.sub.as_str(),
                        self.claims.scopes.iter().map(|s| s.name()).collect::<Vec<_>>().join(", ")
                    ),
                }})
            }
            "ping" => json!({"jsonrpc": "2.0", "id": id, "result": {}}),
            "tools/list" => {
                let list: Vec<Value> = self
                    .visible()
                    .map(|t| json!({"name": t.name, "description": t.description, "inputSchema": (t.schema)()}))
                    .collect();
                json!({"jsonrpc": "2.0", "id": id, "result": {"tools": list}})
            }
            "tools/call" => {
                let name = req
                    .params
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                let args = req
                    .params
                    .get("arguments")
                    .cloned()
                    .unwrap_or_else(|| json!({}));
                // A tool outside the caller's scopes is unknown to it.
                let Some(tool) = self.visible().find(|t| t.name == name) else {
                    return Some(rpc_error(&id, -32602, &format!("unknown tool: {name}")));
                };
                // What an agent writes is redacted like what it reads: a
                // secret it saw in a trace must not land in the store.
                let args = if matches!(
                    tool.scope,
                    Scope::RunlogWrite
                        | Scope::FindingsWrite
                        | Scope::FindingsStatus
                        | Scope::CalibrationWrite
                ) {
                    redact::json(&args)
                } else {
                    args
                };
                let result = match (tool.call)(&self.ctx, &self.claims, args) {
                    Ok(v) => json!({
                        "content": [{"type": "text", "text": serde_json::to_string(&v).unwrap_or_default()}],
                        "structuredContent": v,
                        "isError": false,
                    }),
                    Err(ToolError(m)) => json!({
                        "content": [{"type": "text", "text": m}],
                        "isError": true,
                    }),
                };
                json!({"jsonrpc": "2.0", "id": id, "result": result})
            }
            _ => rpc_error(&id, -32601, "method not found"),
        })
    }

    /// Answer one line of JSON (stdio framing); `None` for notifications.
    #[must_use]
    pub fn handle_line(&self, line: &str) -> Option<Value> {
        match serde_json::from_str::<Request>(line) {
            Ok(r) => self.handle(&r),
            Err(_) => Some(rpc_error(&Value::Null, -32700, "parse error")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::auth::{keygen, mint, verify};
    use crate::analysis::model::Subject;

    fn ctx() -> Arc<Ctx> {
        Arc::new(Ctx {
            lib: Library::new(None, PathBuf::from("/nonexistent"), None),
            skills: Box::new(Vec::new),
            repo: PathBuf::from("/nonexistent"),
            store: None,
        })
    }

    fn claims(sub: &str, scopes: &[Scope]) -> Option<Claims> {
        let k = keygen();
        let t = mint(&k, Subject::parse(sub).ok()?, scopes, 0, 60).ok()?;
        verify(&k.verifying_key(), &t, 1, &[]).ok()
    }

    #[test]
    fn every_tool_has_a_closed_object_schema() {
        for t in tools() {
            let s = (t.schema)();
            assert_eq!(s.get("type"), Some(&json!("object")), "{}", t.name);
            assert_eq!(
                s.get("additionalProperties"),
                Some(&json!(false)),
                "{}",
                t.name
            );
        }
    }

    #[test]
    fn tools_list_shows_only_granted_scopes() {
        let Some(c) = claims("agent:time", &[Scope::TracesRead, Scope::SkillsRead]) else {
            return;
        };
        let srv = Server::new(ctx(), c, Arc::new(tools()));
        let names = srv.visible_names();
        assert!(names.contains(&"session_overview"));
        assert!(names.contains(&"skills_list"));
        assert!(
            !names
                .iter()
                .any(|n| n.starts_with("finding") || n.starts_with("run_") || *n == "calibrate")
        );
        // Calling a tool outside the scopes is "unknown", not "forbidden".
        let r = srv.handle_line(r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"finding_set_status","arguments":{}}}"#);
        let msg = r.and_then(|v| {
            v.pointer("/error/message")
                .and_then(Value::as_str)
                .map(str::to_owned)
        });
        assert_eq!(msg.as_deref(), Some("unknown tool: finding_set_status"));
    }

    #[test]
    fn unknown_fields_and_raw_are_refused() {
        let Some(c) = claims("agent:context", &[Scope::TracesRead]) else {
            return;
        };
        let srv = Server::new(ctx(), c, Arc::new(tools()));
        let extra = srv.handle_line(r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"session_overview","arguments":{"id":"abcdef12","as":"user:alice"}}}"#);
        let text = extra
            .as_ref()
            .and_then(|v| v.pointer("/result/content/0/text"))
            .and_then(Value::as_str)
            .unwrap_or_default();
        assert!(text.contains("unknown field"), "{text}");
        let raw = srv.handle_line(r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"call_get","arguments":{"id":"abcdef12","call":"toolu_1","raw":true}}}"#);
        let text = raw
            .as_ref()
            .and_then(|v| v.pointer("/result/content/0/text"))
            .and_then(Value::as_str)
            .unwrap_or_default();
        assert_eq!(text, "raw text needs traces:read-raw");
    }

    #[test]
    fn protocol_basics() {
        let Some(c) = claims("user:alice", &[Scope::SkillsRead]) else {
            return;
        };
        let srv = Server::new(ctx(), c, Arc::new(tools()));
        let init = srv.handle_line(r#"{"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-03-26"}}"#);
        assert_eq!(
            init.as_ref()
                .and_then(|v| v.pointer("/result/protocolVersion")),
            Some(&json!("2025-03-26"))
        );
        assert!(
            srv.handle_line(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#)
                .is_none()
        );
        let bad = srv.handle_line("{not json");
        assert_eq!(
            bad.and_then(|v| v.pointer("/error/code").cloned()),
            Some(json!(-32700))
        );
        let list = srv.handle_line(r#"{"jsonrpc":"2.0","id":3,"method":"tools/list"}"#);
        let n = list.and_then(|v| {
            v.pointer("/result/tools")
                .and_then(Value::as_array)
                .map(Vec::len)
        });
        assert_eq!(n, Some(2));
    }
}
