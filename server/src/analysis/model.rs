//! What the analysis store holds: runs, findings and calibration notes. Every
//! field is a validated brand or a closed enum, and every struct rejects
//! unknown fields, so a file or a tool call that does not fit is refused
//! whole rather than half-read.
//!
//! A finding has three parts with different owners:
//! - `meta`: written only by the server (who created it, when, in which run,
//!   at which skills commit, and every later change). No tool can set it.
//! - `body`: the claim, written and edited by agents with `findings:write`;
//!   each edit is recorded in `meta.history`.
//! - `evidence`: append-only; entries are added, never edited or removed.

use std::sync::LazyLock;

use regex::Regex;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::types::{BrandError, IsoTimestamp, ModelId, ShortSessionId, SkillName, string_brand};

fn matches(re: &LazyLock<Option<Regex>>, s: &str) -> bool {
    re.as_ref().is_some_and(|r| r.is_match(s))
}

/// Lower-case hex of `bytes`.
#[must_use]
pub fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes.iter().fold(String::new(), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

/// Text an agent may write: no control characters but newline and tab.
fn clean(s: &str, min: usize, max: usize, lines: bool) -> bool {
    let n = s.chars().count();
    n >= min
        && n <= max
        && s.trim() == s
        && s.chars()
            .all(|c| !c.is_control() || (lines && (c == '\n' || c == '\t')))
}

static AGENT: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^[a-z][a-z0-9-]{1,39}$").ok());
static SUBJECT: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^(agent|user):[a-z][a-z0-9-]{1,39}$").ok());
static RUN: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^[0-9]{8}-[0-9]{6}-[a-z][a-z0-9-]{1,39}-[0-9a-f]{4}$").ok());
static FINDING: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"^f-[0-9a-f]{12}$").ok());
static KEY: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^[a-z0-9][a-z0-9:./-]{2,119}$").ok());
static SHA: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"^[0-9a-f]{7,40}$").ok());

string_brand!(
    /// An agent's name: its folder under `agents/` in the skills repo.
    AgentName,
    |s| matches(&AGENT, s)
);
string_brand!(
    /// Who acted: `agent:<name>` or `user:<name>`. Comes only from a verified
    /// token, never from tool input.
    Subject,
    |s| matches(&SUBJECT, s)
);
string_brand!(
    /// A run: `YYYYMMDD-HHMMSS-<agent>-<4 hex>`.
    RunId,
    |s| matches(&RUN, s)
);
string_brand!(
    /// A finding: `f-` and 12 hex characters of the SHA-256 of its key.
    FindingId,
    |s| matches(&FINDING, s)
);
string_brand!(
    /// A finding's stable identity, chosen by the agent so the same problem
    /// seen in another run lands on the same finding: 3–120 of `a-z0-9:./-`,
    /// e.g. `missed-skill:k8s-infra/kubectl-logs`.
    FindingKey,
    |s| matches(&KEY, s)
);
string_brand!(
    /// A git commit hash, 7–40 hex characters.
    CommitSha,
    |s| matches(&SHA, s)
);
string_brand!(
    /// One line, 1–300 characters: the claim of a finding.
    Claim,
    |s| clean(s, 1, 300, false)
);
string_brand!(
    /// Prose, 1–8000 characters; newlines allowed.
    Prose,
    |s| clean(s, 1, 8000, true)
);
string_brand!(
    /// A short note, 1–2000 characters; newlines allowed.
    Note,
    |s| clean(s, 1, 2000, true)
);
string_brand!(
    /// A metric as measured, 1–200 characters, e.g. `+111.5k tokens at turn 639`.
    Metric,
    |s| clean(s, 1, 200, false)
);

impl Subject {
    /// Is this an agent (as opposed to the user)?
    #[must_use]
    pub fn is_agent(&self) -> bool {
        self.as_str().starts_with("agent:")
    }
}

impl RunId {
    /// A fresh id for `agent` at `now` with 16 random bits.
    #[must_use]
    pub fn mint(agent: &AgentName, now: time::OffsetDateTime, random: u16) -> Option<Self> {
        let f = time::macros::format_description!("[year][month][day]-[hour][minute][second]");
        let stamp = now.format(f).ok()?;
        Self::parse(format!("{stamp}-{}-{random:04x}", agent.as_str())).ok()
    }
    /// `YYYY/MM` for the run's folder.
    #[must_use]
    pub fn month_dir(&self) -> String {
        let s = self.as_str();
        format!(
            "{}/{}",
            s.get(..4).unwrap_or("0000"),
            s.get(4..6).unwrap_or("00")
        )
    }
}

impl FindingId {
    /// The id of a key.
    #[must_use]
    pub fn of(key: &FindingKey) -> Self {
        use sha2::Digest as _;
        let h = sha2::Sha256::digest(key.as_str().as_bytes());
        let hex = hex(h.get(..6).unwrap_or_default());
        Self(format!("f-{hex}"))
    }
}

/// What kind of problem a finding names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum FindingType {
    /// Wall-clock or model time spent where it did not need to be.
    TimeSink,
    /// Context grew by a lot for little use.
    ContextSpike,
    /// The right tool or skill was reached late.
    SlowDiscovery,
    /// A skill that fit the task was never used.
    MissedSkill,
    /// A skill was used but misled or lacked what was needed.
    SkillGap,
    /// A tool kept failing or was used wrongly.
    ToolFailure,
    /// The router, provider or harness caused it (cache, model switch).
    Infrastructure,
    /// Anything else.
    Other,
}

/// How much it matters.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "kebab-case")]
pub enum Severity {
    /// Worth knowing.
    Low,
    /// Worth fixing.
    Medium,
    /// Fix first.
    High,
}

/// Where a finding stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum FindingStatus {
    /// New, not yet reviewed.
    Open,
    /// Reviewed and agreed.
    Accepted,
    /// Reviewed and wrong or not worth it.
    Rejected,
    /// Same as another finding.
    Duplicate,
    /// A fix landed (`meta.fix_commit`).
    Fixed,
}

/// The kind of change a finding proposes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum FixKind {
    /// Change an existing skill's text.
    SkillEdit,
    /// Change a skill's description or triggers so it is found.
    SkillTrigger,
    /// Write a new skill.
    NewSkill,
    /// Change a tool, hook or MCP server.
    ToolConfig,
    /// Change the router, provider or harness.
    Infrastructure,
    /// Nothing to change yet; more evidence needed.
    None,
}

/// What to change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProposedFix {
    /// The kind of change.
    pub kind: FixKind,
    /// The change, concretely.
    pub text: Prose,
}

/// The part of a finding agents write.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Body {
    /// The kind of problem.
    #[serde(rename = "type")]
    pub kind: FindingType,
    /// How much it matters.
    pub severity: Severity,
    /// Skills it concerns (may be empty).
    pub skills: Vec<SkillName>,
    /// One line: what is wrong.
    pub claim: Claim,
    /// Why, with the reasoning from the evidence.
    pub why: Prose,
    /// What to change.
    pub proposed_fix: ProposedFix,
    /// Where it stands. Only `findings:status` may change it.
    pub status: FindingStatus,
}

/// A body edit: only the fields given change.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BodyPatch {
    /// New severity.
    pub severity: Option<Severity>,
    /// New skill list.
    pub skills: Option<Vec<SkillName>>,
    /// New claim.
    pub claim: Option<Claim>,
    /// New reasoning.
    pub why: Option<Prose>,
    /// New proposed fix.
    pub proposed_fix: Option<ProposedFix>,
}

/// One piece of evidence: where in which trace, and what was measured.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Evidence {
    /// The session.
    pub trace: ShortSessionId,
    /// Turn indexes it points at (at most 50).
    pub steps: Vec<usize>,
    /// The measurement, as read from the tools.
    pub metric: Metric,
    /// What it shows.
    pub note: Note,
}

/// Evidence as stored: stamped by the server with who added it and when.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Stamped {
    /// The session.
    pub trace: ShortSessionId,
    /// Turn indexes it points at.
    pub steps: Vec<usize>,
    /// The measurement.
    pub metric: Metric,
    /// What it shows.
    pub note: Note,
    /// The run that added it.
    pub run: RunId,
    /// Who added it.
    pub by: Subject,
    /// When.
    pub at: IsoTimestamp,
}

/// Who created something, when, where.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Created {
    /// When.
    pub at: IsoTimestamp,
    /// Who.
    pub by: Subject,
    /// In which run.
    pub run: RunId,
    /// The skills repo commit at the time.
    pub skills_commit: Option<CommitSha>,
}

/// One recorded change to a finding.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Change {
    /// When.
    pub at: IsoTimestamp,
    /// Who.
    pub by: Subject,
    /// In which run.
    pub run: RunId,
    /// What changed: a body field, `status` or `evidence`.
    pub field: String,
    /// The value before, as JSON (absent for evidence).
    pub from: Option<serde_json::Value>,
}

/// The server-owned part of a finding.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Meta {
    /// The id (from `key`).
    pub id: FindingId,
    /// The key it was created under.
    pub key: FindingKey,
    /// Creation.
    pub created: Created,
    /// Every change since, oldest first.
    pub history: Vec<Change>,
    /// The commit that fixed it, once known.
    pub fix_commit: Option<CommitSha>,
}

/// A finding.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Finding {
    /// Server-owned provenance.
    pub meta: Meta,
    /// The claim.
    pub body: Body,
    /// Append-only evidence.
    pub evidence: Vec<Stamped>,
}

/// Where a run stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum RunState {
    /// Writing.
    Open,
    /// Finished and committed.
    Closed,
}

/// One write a run made, recorded by the server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Write {
    /// When.
    pub at: IsoTimestamp,
    /// The tool.
    pub op: String,
    /// The finding it touched, if any.
    pub finding: Option<FindingId>,
}

/// A note an agent added to its run log.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunNote {
    /// When.
    pub at: IsoTimestamp,
    /// The note.
    pub text: Note,
}

/// A run: one agent analysing one or more sessions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Run {
    /// The id.
    pub id: RunId,
    /// The agent.
    pub agent: AgentName,
    /// Who opened it (the token subject; only it may write in this run).
    pub by: Subject,
    /// The sessions analysed.
    pub subject: Vec<ShortSessionId>,
    /// When it opened.
    pub opened: IsoTimestamp,
    /// When it closed.
    pub closed: Option<IsoTimestamp>,
    /// Open or closed.
    pub state: RunState,
    /// The model the harness asked for.
    pub model: Option<ModelId>,
    /// The models the router actually used, filled in by the harness.
    pub routed: Vec<ModelId>,
    /// The skills repo commit when it opened.
    pub skills_commit: Option<CommitSha>,
    /// The agent's notes, in order.
    pub notes: Vec<RunNote>,
    /// Every write, in order (server-recorded).
    pub writes: Vec<Write>,
    /// The agent's closing summary.
    pub summary: Option<Prose>,
    /// The commit that recorded it.
    pub commit: Option<CommitSha>,
}

/// One calibration note: the user's judgement on an agent's output.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Calibration {
    /// When.
    pub at: IsoTimestamp,
    /// Who.
    pub by: Subject,
    /// The finding it is about, if any.
    pub finding: Option<FindingId>,
    /// The note.
    pub text: Note,
}

impl Stamped {
    /// Stamp `e` as added by `by` in `run` at `at`.
    #[must_use]
    pub fn new(e: Evidence, run: RunId, by: Subject, at: IsoTimestamp) -> Self {
        Self {
            trace: e.trace,
            steps: e.steps,
            metric: e.metric,
            note: e.note,
            run,
            by,
            at,
        }
    }
}

/// A file failed to parse or a brand failed to validate.
pub type ModelError = BrandError;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brands_validate() {
        assert!(Subject::parse("agent:time").is_ok_and(|s| s.is_agent()));
        assert!(Subject::parse("user:alice").is_ok_and(|s| !s.is_agent()));
        assert!(Subject::parse("root").is_err());
        assert!(Claim::parse("one line").is_ok());
        assert!(Claim::parse("two\nlines").is_err());
        assert!(Claim::parse(" padded").is_err());
        assert!(Prose::parse("a\nb").is_ok());
        assert!(Prose::parse("bell\u{7}").is_err());
        assert!(FindingKey::parse("missed-skill:k8s-infra/logs").is_ok());
        assert!(FindingKey::parse("Has Spaces").is_err());
        let k = FindingKey::parse("abc").ok();
        let id = k.as_ref().map(FindingId::of);
        assert!(
            id.as_ref()
                .is_some_and(|i| FindingId::parse(i.as_str()).is_ok())
        );
        let a = AgentName::parse("time").ok();
        let r = a.and_then(|a| RunId::mint(&a, time::OffsetDateTime::UNIX_EPOCH, 0xbeef));
        assert_eq!(
            r.as_ref().map(RunId::as_str),
            Some("19700101-000000-time-beef")
        );
        assert_eq!(r.map(|r| r.month_dir()), Some("1970/01".to_owned()));
    }

    #[test]
    fn unknown_fields_are_refused() {
        let ok = r#"{"trace":"abcdef12","steps":[1],"metric":"m","note":"n"}"#;
        assert!(serde_json::from_str::<Evidence>(ok).is_ok());
        let extra = r#"{"trace":"abcdef12","steps":[1],"metric":"m","note":"n","by":"user:x"}"#;
        assert!(serde_json::from_str::<Evidence>(extra).is_err());
    }
}
