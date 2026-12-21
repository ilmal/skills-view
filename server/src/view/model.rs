//! What the workspace shows, derived once per request from an API snapshot:
//! the visible entries (baby mode applied), their links, trigger phrases,
//! checks, trace heat and the headline figures.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::LazyLock;

use regex::Regex;

use crate::api::{
    Context, Kind, Meta, Skill, Skills, Tier, Trace, TraceDetail, TraceEvent, Traces, Usage,
    Visibility,
};
use crate::types::{DomainName, ShortSessionId, SkillName};

/// Body lines above this break the rule.
pub const RULE: u64 = 500;
/// Where skills live, as shown in breadcrumbs.
pub const ROOT: &str = "~/.claude/skills";

/// Everything the API serves, at one moment.
#[derive(Debug, Clone)]
pub struct Snapshot {
    /// `/api/meta`.
    pub meta: Meta,
    /// `/api/skills`.
    pub skills: Skills,
    /// `/api/context`.
    pub context: Context,
    /// `/api/usage`.
    pub usage: Usage,
    /// `/api/traces`.
    pub traces: Traces,
    /// The skill-navigator logs (live only; empty in the demo).
    pub nav: crate::nav::Nav,
}

/// Where snapshots come from: the live repo, or the embedded demo.
pub trait Source: Send + Sync {
    /// The current snapshot.
    fn snapshot(&self) -> Snapshot;
    /// One session's detail; `sub` selects a subagent's own ledger.
    fn detail(&self, id: &ShortSessionId, sub: Option<&str>) -> Option<TraceDetail>;
    /// Live data (vs. a fixed snapshot).
    fn live(&self) -> bool;
}

impl Kind {
    /// Kinds in display order.
    pub const ORDER: [Self; 7] = [
        Self::Skill,
        Self::Runbook,
        Self::Gotcha,
        Self::Guide,
        Self::Map,
        Self::Reference,
        Self::Unset,
    ];

    /// Singular label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Skill => "Skill",
            Self::Runbook => "Runbook",
            Self::Gotcha => "Gotchas",
            Self::Guide => "Guide",
            Self::Map => "System map",
            Self::Reference => "Reference",
            Self::Unset => "Unclassified",
        }
    }

    /// Plural label.
    #[must_use]
    pub const fn plural(self) -> &'static str {
        match self {
            Self::Skill => "Skills",
            Self::Runbook => "Runbooks",
            Self::Gotcha => "Gotchas",
            Self::Guide => "Guides",
            Self::Map => "System maps",
            Self::Reference => "References",
            Self::Unset => "Unclassified",
        }
    }

    /// Short chip label on the map.
    #[must_use]
    pub const fn chip(self) -> &'static str {
        match self {
            Self::Map => "Maps",
            Self::Reference => "Refs",
            _ => self.plural(),
        }
    }

    /// One-line definition.
    #[must_use]
    pub const fn blurb(self) -> &'static str {
        match self {
            Self::Skill => "A task you ask for. Claude executes the procedure end to end.",
            Self::Runbook => "Step-by-step diagnosis for a known ticket shape.",
            Self::Gotcha => "Project-specific traps to know before touching code or data.",
            Self::Guide => "Cross-project practice: how to do a kind of work well.",
            Self::Map => "How a system, machine or repo is wired and operated.",
            Self::Reference => "A domain knowledge base to look things up in.",
            Self::Unset => "No kind: in its SKILL.md frontmatter yet, so this view does not guess.",
        }
    }

    /// The CSS colour for this kind.
    #[must_use]
    pub const fn color(self) -> &'static str {
        match self {
            Self::Skill => "var(--color-k-skill)",
            Self::Runbook => "var(--color-k-runbook)",
            Self::Gotcha => "var(--color-k-gotcha)",
            Self::Guide => "var(--color-k-guide)",
            Self::Map => "var(--color-k-map)",
            Self::Reference => "var(--color-k-reference)",
            Self::Unset => "var(--color-k-unset)",
        }
    }

    /// Knowledge the agent reads, as opposed to a task it runs.
    #[must_use]
    pub const fn is_knowledge(self) -> bool {
        !matches!(self, Self::Skill | Self::Unset)
    }
}

/// One visible entry with everything derived from it.
#[derive(Debug, Clone)]
pub struct Entry {
    /// The API record.
    pub s: Skill,
    /// Listing tokens (0 for library entries).
    pub tok: u64,
    /// Entries this one links to.
    pub out: Vec<SkillName>,
    /// Entries linking here.
    pub inbound: Vec<SkillName>,
    /// Quoted trigger phrases in the description.
    pub triggers: Vec<String>,
    /// Lower-cased search text.
    pub hay: String,
    /// Things worth fixing.
    pub checks: Vec<String>,
}

impl Entry {
    /// Shorthand.
    #[must_use]
    pub const fn name(&self) -> &SkillName {
        &self.s.name
    }

    /// Shorthand.
    #[must_use]
    pub const fn kind(&self) -> Kind {
        self.s.kind
    }

    /// Body lines.
    #[must_use]
    pub const fn lines(&self) -> u64 {
        self.s.lines.get()
    }

    /// Search hit on name, description or reference file.
    #[must_use]
    pub fn matches(&self, q: &str) -> bool {
        self.hay.contains(q)
            || self
                .s
                .references
                .iter()
                .any(|f| f.as_str().to_lowercase().contains(q))
    }
}

/// Counts per kind of trace contact.
#[derive(Debug, Clone, Default)]
pub struct TraceStats {
    /// Distinct skills touched.
    pub nodes: BTreeSet<SkillName>,
    /// Skill tool calls.
    pub invokes: usize,
    /// Reference reads.
    pub refs: usize,
    /// First skill touched.
    pub entry: Option<SkillName>,
}

/// The derived workspace.
#[derive(Debug)]
pub struct Model {
    /// Visible entries, in API order.
    pub all: Vec<Entry>,
    /// Entries before the baby-mode filter.
    pub total: usize,
    /// Name → index into `all`.
    index: HashMap<SkillName, usize>,
    /// Areas, most entries first.
    pub areas: Vec<DomainName>,
    /// The always-on listing.
    pub context: Context,
    /// Meta.
    pub meta: Meta,
    /// Usage totals.
    pub usage: Usage,
    /// Visible sessions.
    pub traces: Vec<Trace>,
    /// Per-session stats, aligned with `traces`.
    pub stats: Vec<TraceStats>,
    /// Sessions in the snapshot before the baby-mode filter.
    pub traces_total: usize,
    /// Sessions touching each entry.
    pub heat: HashMap<SkillName, u64>,
    /// Dropped first if the budget were enforced.
    pub dropped: BTreeSet<SkillName>,
    /// Showcase filter on.
    pub baby: bool,
    /// Live data.
    pub live: bool,
    /// Navigator health (live only).
    pub nav: crate::nav::Nav,
}

static WIKI: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"\[\[([^\]]+)\]\]").ok());
static QUOTED: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r#""([^"]{3,80})""#).ok());
static ENDS_CLEAN: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r#"[.!?)"'`]\s*$"#).ok());

fn captures(re: &LazyLock<Option<Regex>>, s: &str) -> Vec<String> {
    re.as_ref().map_or_else(Vec::new, |r| {
        r.captures_iter(s)
            .filter_map(|c| c.get(1))
            .map(|m| m.as_str().to_owned())
            .collect()
    })
}

fn dedup(v: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut seen = BTreeSet::new();
    v.into_iter().filter(|x| seen.insert(x.clone())).collect()
}

/// `1,234`.
#[must_use]
pub fn fmt(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// A non-negative float rounded to a whole number (0 for NaN or negatives).
#[must_use]
pub fn whole(v: f64) -> u64 {
    format!("{:.0}", v.max(0.0)).parse().unwrap_or(0)
}

/// An ISO timestamp cut to `len` characters with `T` shown as a space.
#[must_use]
pub fn stamp(s: Option<&str>, len: usize) -> String {
    s.and_then(|s| s.get(..len))
        .unwrap_or_default()
        .replace('T', " ")
}

/// `1.2k` above 999, else `fmt`.
#[must_use]
pub fn k1(n: u64) -> String {
    if n >= 1000 {
        format!("{:.1}k", ratio(n, 1000))
    } else {
        fmt(n)
    }
}

/// `a / b` as a float, for display and geometry only.
#[must_use]
pub fn ratio(a: u64, b: u64) -> f64 {
    if b == 0 { 0.0 } else { num(a) / num(b) }
}

/// A count as a float, for display and geometry only.
#[must_use]
pub fn num(n: u64) -> f64 {
    f64::from(u32::try_from(n).unwrap_or(u32::MAX))
}

/// `+42s`, `+3m05s`.
#[must_use]
pub fn dtf(d: u64) -> String {
    if d >= 60 {
        format!("+{}m{:02}s", d / 60, d % 60)
    } else {
        format!("+{d}s")
    }
}

fn trace_stats(t: &Trace) -> TraceStats {
    let mut st = TraceStats::default();
    for e in &t.events {
        st.nodes.insert(e.node().clone());
        match e {
            TraceEvent::Invoke { .. } => st.invokes += 1,
            TraceEvent::Ref { .. } => st.refs += 1,
            TraceEvent::Read { .. } => {}
        }
    }
    st.entry = t.events.first().map(|e| e.node().clone());
    st
}

impl Model {
    /// Derive the workspace from a snapshot.
    #[must_use]
    pub fn new(snap: Snapshot, baby: bool, live: bool) -> Self {
        let total = snap.skills.skills.len();
        let visible: Vec<Skill> = snap
            .skills
            .skills
            .into_iter()
            .filter(|s| !baby || s.visibility == Visibility::Public)
            .collect();
        let names: BTreeSet<SkillName> = visible.iter().map(|s| s.name.clone()).collect();
        let tok_of: HashMap<&SkillName, u64> = snap
            .context
            .entries
            .iter()
            .map(|e| (&e.name, e.tokens_est.get()))
            .collect();
        let mut all: Vec<Entry> = visible
            .iter()
            .map(|s| {
                // Only always-on descriptions sit in the listing; library entries cost 0 until read.
                let tok = if s.tier == Tier::AlwaysOn {
                    tok_of.get(&s.name).copied().unwrap_or((s.desc_chars.get() + 2) / 4)
                } else {
                    0
                };
                let wiki = captures(&WIKI, &s.description);
                let out: Vec<SkillName> = dedup(s.xrefs.iter().map(ToString::to_string).chain(wiki))
                    .into_iter()
                    .filter_map(|x| SkillName::parse(x).ok())
                    .filter(|x| names.contains(x) && *x != s.name)
                    .collect();
                let mut checks = Vec::new();
                let lines = s.lines.get();
                if lines > RULE {
                    checks.push(format!(
                        "Body is {} lines, {:.1}× the {RULE}-line rule: move depth into references/",
                        fmt(lines),
                        ratio(lines, RULE)
                    ));
                }
                if !ENDS_CLEAN.as_ref().is_some_and(|r| r.is_match(s.description.trim())) {
                    checks.push("Description looks cut off mid-sentence, so the listing shows an incomplete trigger".to_owned());
                }
                if tok > 250 {
                    checks.push(format!("Description costs ~{tok} tok every session; trim it to what triggers the match"));
                }
                Entry {
                    tok,
                    out,
                    inbound: Vec::new(),
                    triggers: dedup(captures(&QUOTED, &s.description)),
                    hay: format!("{} {}", s.name.as_str().replace('-', " "), s.description).to_lowercase(),
                    checks,
                    s: s.clone(),
                }
            })
            .collect();
        let inbound: Vec<Vec<SkillName>> = all
            .iter()
            .map(|e| {
                all.iter()
                    .filter(|o| o.out.contains(e.name()))
                    .map(|o| o.name().clone())
                    .collect()
            })
            .collect();
        for (e, i) in all.iter_mut().zip(inbound) {
            e.inbound = i;
        }
        let index = all
            .iter()
            .enumerate()
            .map(|(i, e)| (e.name().clone(), i))
            .collect();

        let mut area_n: BTreeMap<DomainName, usize> = BTreeMap::new();
        for e in &all {
            *area_n.entry(e.s.domain.clone()).or_default() += 1;
        }
        let mut areas: Vec<(DomainName, usize)> = area_n.into_iter().collect();
        areas.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

        let traces_total = snap.traces.traces.len();
        let traces: Vec<Trace> = snap
            .traces
            .traces
            .into_iter()
            .filter(|t| t.events.iter().all(|e| names.contains(e.node())))
            .map(|mut t| {
                if baby {
                    t.task = format!("session {} (prompt hidden in baby mode)", t.id);
                }
                t
            })
            .collect();
        let stats: Vec<TraceStats> = traces.iter().map(trace_stats).collect();
        let mut heat: HashMap<SkillName, u64> = HashMap::new();
        for st in &stats {
            for n in &st.nodes {
                *heat.entry(n.clone()).or_default() += 1;
            }
        }
        Self {
            all,
            total,
            index,
            areas: areas.into_iter().map(|(a, _)| a).collect(),
            dropped: snap.context.dropped_if_enforced.iter().cloned().collect(),
            context: snap.context,
            meta: snap.meta,
            usage: snap.usage,
            traces,
            stats,
            traces_total,
            heat,
            baby,
            live,
            nav: snap.nav,
        }
    }

    /// A visible entry by name.
    #[must_use]
    pub fn get(&self, n: &SkillName) -> Option<&Entry> {
        self.index.get(n).and_then(|&i| self.all.get(i))
    }

    /// Visible entries of a kind.
    pub fn of_kind(&self, k: Kind) -> impl Iterator<Item = &Entry> {
        self.all.iter().filter(move |e| e.kind() == k)
    }

    /// Visible entries of a kind, counted.
    #[must_use]
    pub fn count(&self, k: Kind) -> usize {
        self.of_kind(k).count()
    }

    /// Knowledge entries.
    #[must_use]
    pub fn knowledge(&self) -> usize {
        self.all.iter().filter(|e| e.kind().is_knowledge()).count()
    }

    /// Reference files across visible entries.
    #[must_use]
    pub fn ref_total(&self) -> usize {
        self.all.iter().map(|e| e.s.references.len()).sum()
    }

    /// Cross-links across visible entries.
    #[must_use]
    pub fn link_total(&self) -> usize {
        self.all.iter().map(|e| e.out.len()).sum()
    }

    /// Listing tokens of visible entries.
    #[must_use]
    pub fn visible_tokens(&self) -> u64 {
        self.all.iter().map(|e| e.tok).sum()
    }

    /// Listing tokens ÷ budget.
    #[must_use]
    pub fn budget_ratio(&self) -> f64 {
        ratio(
            self.context.total_tokens_est.get(),
            self.context.budget_tokens.get(),
        )
    }

    /// Sessions that touched `n`.
    #[must_use]
    pub fn heat_of(&self, n: &SkillName) -> u64 {
        self.heat.get(n).copied().unwrap_or(0)
    }

    /// The selected session, defaulting to the newest.
    #[must_use]
    pub fn trace(&self, id: Option<&ShortSessionId>) -> Option<(usize, &Trace)> {
        id.and_then(|id| self.traces.iter().enumerate().find(|(_, t)| t.id == *id))
            .or_else(|| self.traces.first().map(|t| (0, t)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn number_formats() {
        assert_eq!(fmt(1_234_567), "1,234,567");
        assert_eq!(fmt(999), "999");
        assert_eq!(k1(1900), "1.9k");
        assert_eq!(dtf(125), "+2m05s");
        assert_eq!(dtf(9), "+9s");
    }
}
