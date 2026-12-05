//! `/api/meta`, `/api/skills`, `/api/context`, `/api/usage`, built from the
//! repo and the usage log.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::api::{
    Context, ContextEntry, Kind, Meta, Skill, SkillUsage, Skills, Status, Tier, Usage, UsageKind,
};
use crate::config::Config;
use crate::repo::{self, LoadedSkill};
use crate::types::{
    CharCount, HostName, IsoDate, IsoTimestamp, LineCount, SkillName, TokenCount, UseCount,
};
use crate::usage::{self, Showcase, UsageRow};

fn len(n: usize) -> u64 {
    u64::try_from(n).unwrap_or(u64::MAX)
}

#[derive(Default)]
struct Tally {
    total: UseCount,
    invocations: UseCount,
    reads: UseCount,
    hosts: BTreeMap<HostName, UseCount>,
    last: Option<IsoTimestamp>,
}

fn tally(rows: &[UsageRow]) -> HashMap<SkillName, Tally> {
    let mut out: HashMap<SkillName, Tally> = HashMap::new();
    for r in rows {
        let t = out.entry(r.name.clone()).or_default();
        t.total = t.total.incremented();
        match r.kind {
            UsageKind::Invoke => t.invocations = t.invocations.incremented(),
            UsageKind::ReadLibrary => t.reads = t.reads.incremented(),
        }
        let h = t.hosts.entry(r.host.clone()).or_default();
        *h = h.incremented();
        if t.last.as_ref().is_none_or(|l| r.ts.as_str() > l.as_str()) {
            t.last = Some(r.ts.clone());
        }
    }
    out
}

fn total_of(uses: &HashMap<SkillName, Tally>, name: &SkillName) -> u64 {
    uses.get(name).map_or(0, |t| t.total.get())
}

/// `/api/meta`.
#[must_use]
pub fn meta(cfg: &Config) -> Meta {
    let rows = usage::read(cfg.usage_log.as_deref());
    Meta {
        generated_at: IsoTimestamp::now(),
        usage_rows: len(rows.len()),
        usage_first: rows.first().map(|r| r.ts.clone()),
        usage_last: rows.last().map(|r| r.ts.clone()),
        budget_tokens: TokenCount::LISTING_BUDGET,
    }
}

fn skill(
    s: &LoadedSkill,
    names: &[SkillName],
    uses: &HashMap<SkillName, Tally>,
    sc: &Showcase,
    changes: &HashMap<String, crate::types::IsoDate>,
) -> Skill {
    let name = &s.at.name;
    // A cross-reference is another skill's name in backticks; bare words give false edges.
    let mut xrefs: Vec<SkillName> = names
        .iter()
        .filter(|o| *o != name && s.file.body.contains(&format!("`{o}`")))
        .cloned()
        .collect();
    xrefs.sort();
    let u = uses.get(name);
    Skill {
        name: name.clone(),
        kind: s.fm.kind.unwrap_or(Kind::Unset),
        status: s.fm.status.unwrap_or(Status::Active),
        tier: s.at.tier,
        domain: s.at.domain.clone(),
        path: s.at.path.clone(),
        description: s.fm.description.clone(),
        desc_chars: CharCount::of(&s.fm.description),
        created: s.fm.created.clone(),
        updated: s.fm.updated.clone(),
        changed: changes.get(s.at.path.as_str()).cloned(),
        lines: LineCount::of(&s.file.body),
        references: repo::reference_files(&s.at),
        xrefs,
        usage: SkillUsage {
            total: u.map_or(UseCount::ZERO, |t| t.total),
            invocations: u.map_or(UseCount::ZERO, |t| t.invocations),
            reads: u.map_or(UseCount::ZERO, |t| t.reads),
            hosts: u.map_or_default(|t| t.hosts.clone()),
            last: u.and_then(|t| t.last.clone()),
        },
        visibility: sc.visibility(name),
    }
}

/// `/api/skills`: most-used first, then by name.
#[must_use]
pub fn skills(cfg: &Config) -> Skills {
    let sc = Showcase::read(cfg.showcase.as_deref());
    let all = repo::load_all(&cfg.repo);
    let names: Vec<SkillName> = all.iter().map(|s| s.at.name.clone()).collect();
    let uses = tally(&usage::read(cfg.usage_log.as_deref()));
    let changes = repo::skill_changes(&cfg.repo);
    let mut out: Vec<Skill> = all
        .iter()
        .map(|s| skill(s, &names, &uses, &sc, &changes))
        .collect();
    out.sort_by(|a, b| {
        b.usage
            .total
            .get()
            .cmp(&a.usage.total.get())
            .then_with(|| a.name.cmp(&b.name))
    });
    Skills {
        skills: out,
        generated_at: IsoTimestamp::now(),
    }
}

/// Always-on descriptions' characters.
#[must_use]
pub fn base_chars(all: &[LoadedSkill]) -> u64 {
    all.iter()
        .filter(|s| s.at.tier == Tier::AlwaysOn)
        .map(|s| CharCount::of(&s.fm.description).get())
        .sum()
}

/// `/api/context`: the always-on listing against its budget.
#[must_use]
pub fn context(cfg: &Config) -> Context {
    let sc = Showcase::read(cfg.showcase.as_deref());
    let uses = tally(&usage::read(cfg.usage_log.as_deref()));
    let mut entries: Vec<ContextEntry> = repo::load_all(&cfg.repo)
        .into_iter()
        .filter(|s| s.at.tier == Tier::AlwaysOn)
        .map(|s| {
            let chars = CharCount::of(&s.fm.description);
            ContextEntry {
                visibility: sc.visibility(&s.at.name),
                name: s.at.name,
                description: s.fm.description,
                chars,
                tokens_est: TokenCount::from_chars(chars.get()),
            }
        })
        .collect();
    entries.sort_by_key(|e| Reverse(e.chars.get()));
    let total_chars = entries.iter().fold(CharCount::ZERO, |a, e| a.plus(e.chars));
    let total = TokenCount::from_chars(total_chars.get());
    let budget = TokenCount::LISTING_BUDGET;
    // If the budget were enforced, the least-used descriptions would be dropped first.
    let mut dropped = Vec::new();
    if total.get() > budget.get() {
        let mut ranked: Vec<&ContextEntry> = entries.iter().collect();
        ranked.sort_by_key(|e| Reverse(total_of(&uses, &e.name)));
        let mut kept = 0;
        for e in ranked {
            if kept + e.tokens_est.get() <= budget.get() {
                kept += e.tokens_est.get();
            } else {
                dropped.push(e.name.clone());
            }
        }
    }
    Context {
        budget_tokens: budget,
        count: len(entries.len()),
        entries,
        total_chars,
        total_tokens_est: total,
        overflow: total.get() > budget.get(),
        dropped_if_enforced: dropped,
        generated_at: IsoTimestamp::now(),
    }
}

/// `/api/usage`.
#[must_use]
pub fn usage(cfg: &Config) -> Usage {
    let rows = usage::read(cfg.usage_log.as_deref());
    let mut daily: BTreeMap<IsoDate, BTreeMap<HostName, UseCount>> = BTreeMap::new();
    let mut kinds: BTreeMap<UsageKind, UseCount> = BTreeMap::new();
    // First-appearance order, so ties in the top list keep log order.
    let mut per_skill: Vec<(SkillName, UseCount)> = Vec::new();
    let mut index: HashMap<SkillName, usize> = HashMap::new();
    for r in &rows {
        if let Some(day) = r.ts.date() {
            let h = daily
                .entry(day)
                .or_default()
                .entry(r.host.clone())
                .or_default();
            *h = h.incremented();
        }
        let k = kinds.entry(r.kind).or_default();
        *k = k.incremented();
        let i = *index.entry(r.name.clone()).or_insert_with(|| {
            per_skill.push((r.name.clone(), UseCount::ZERO));
            per_skill.len().saturating_sub(1)
        });
        if let Some(e) = per_skill.get_mut(i) {
            e.1 = e.1.incremented();
        }
    }
    let mut top = per_skill;
    top.sort_by_key(|e| Reverse(e.1.get()));
    top.truncate(10);
    let mut dead: Vec<SkillName> = repo::list(&cfg.repo)
        .into_iter()
        .map(|s| s.name)
        .filter(|n| !index.contains_key(n))
        .collect();
    dead.sort();
    let hosts: BTreeSet<HostName> = rows.iter().map(|r| r.host.clone()).collect();
    Usage {
        daily,
        kinds,
        top,
        dead,
        hosts: hosts.into_iter().collect(),
        total: len(rows.len()),
        data_note: rows.is_empty().then(|| {
            "no usage logged yet; install hooks/ and charts fill in as sessions run".to_owned()
        }),
        generated_at: IsoTimestamp::now(),
    }
}
