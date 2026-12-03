//! skills-doctor: lint a skills repo and generate `library/INDEX.md`.
//! Rules are documented in `spec/SKILL-SPEC.md`. Report-only: `check` never
//! edits skills; `index` writes only `library/INDEX.md`.

use std::collections::HashSet;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use time::OffsetDateTime;

use crate::api::{Kind, Tier};
use crate::frontmatter::Value;
use crate::repo::{self, LoadedSkill};
use crate::types::{CharCount, IsoDate, LineCount, SkillName, TokenCount};

/// How bad a finding is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    /// Fails the check.
    Error,
    /// Reported only.
    Warn,
}

/// One problem with one skill.
#[derive(Debug, Clone)]
pub struct Finding {
    /// Severity.
    pub level: Level,
    /// Skill.
    pub skill: SkillName,
    /// What is wrong.
    pub message: String,
}

/// `updated:` older than this is stale.
pub const STALE_DAYS: i64 = 180;
/// Description soft limit.
pub const MAX_DESCRIPTION: u64 = 1000;
/// Claude Code truncates descriptions here.
pub const HARD_CAP_DESCRIPTION: u64 = 1536;
/// Body soft limit.
pub const MAX_BODY_LINES: u64 = 500;
/// Bodies longer than this should have numbered steps.
pub const STEPS_AFTER_LINES: u64 = 100;
const DEAD_DAYS_NOTE: &str =
    "~90 days of zero uses = prune candidate (nudge only, never auto-remove)";
const SCANNED: [&str; 7] = ["md", "sh", "py", "json", "yaml", "yml", "txt"];

fn re(p: &str) -> Option<Regex> {
    Regex::new(p).ok()
}

static SECRETS: LazyLock<Vec<(Regex, &'static str)>> = LazyLock::new(|| {
    [
        (r"AKIA[0-9A-Z]{16}", "AWS key"),
        (r"ghp_[A-Za-z0-9]{20,}", "GitHub PAT"),
        (r"github_pat_[A-Za-z0-9_]{20,}", "GitHub fine-grained PAT"),
        (r"xox[abp]-[A-Za-z0-9-]{10,}", "Slack token"),
        (r"sk-[A-Za-z0-9_]{20,}", "sk- key"),
        (r"-----BEGIN [A-Z ]*PRIVATE KEY-----", "private key"),
    ]
    .into_iter()
    .filter_map(|(p, l)| Some((re(p)?, l)))
    .collect()
});
static READ_FIRST: LazyLock<Option<Regex>> =
    LazyLock::new(|| re(r"(?i)⚠|CRITICAL|HARD GATE|PROD|READ FIRST|READ BEFORE"));
static NUMBERED_STEP: LazyLock<Option<Regex>> =
    LazyLock::new(|| re(r"(?m)^\s*(?:\d+\.|[-*]\s\*\*)"));

fn hit(r: &LazyLock<Option<Regex>>, s: &str) -> bool {
    r.as_ref().is_some_and(|r| r.is_match(s))
}

fn rel(base: &Path, p: &Path) -> String {
    p.strip_prefix(base)
        .unwrap_or(p)
        .to_string_lossy()
        .into_owned()
}

/// Every rule, for one skill.
#[must_use]
#[allow(clippy::too_many_lines)] // one flat list of independent rules
pub fn check_skill(
    s: &LoadedSkill,
    repo_dir: &Path,
    today: OffsetDateTime,
    exempt: &HashSet<String>,
) -> Vec<Finding> {
    let mut out = Vec::new();
    let mut add = |level, message: String| {
        out.push(Finding {
            level,
            skill: s.at.name.clone(),
            message,
        });
    };
    let f = &s.file;
    let desc = &s.fm.description;

    if f.text("name").is_none_or(str::is_empty) || desc.is_empty() {
        add(
            Level::Error,
            "missing/invalid frontmatter (name/description)".to_owned(),
        );
    }
    let meta = match f.raw.get("metadata") {
        Some(Value::Map(m)) => Some(m),
        _ => None,
    };
    if meta
        .and_then(|m| m.get("kind"))
        .and_then(|k| Kind::declared(k))
        .is_none()
    {
        let mut kinds: Vec<&str> = Kind::DECLARABLE.iter().map(|k| k.as_str()).collect();
        kinds.sort_unstable();
        add(
            Level::Warn,
            format!("metadata.kind missing or not one of {}", kinds.join("|")),
        );
    }
    if meta
        .and_then(|m| m.get("status"))
        .is_some_and(|s| s != "active" && s != "stale")
    {
        add(
            Level::Warn,
            "metadata.status must be active or stale".to_owned(),
        );
    }
    let chars = CharCount::of(desc).get();
    if chars > MAX_DESCRIPTION {
        add(
            Level::Warn,
            format!(
                "description {chars} chars (>{MAX_DESCRIPTION}, hard cap {HARD_CAP_DESCRIPTION})"
            ),
        );
    }
    let lines = LineCount::of(&f.body).get();
    if lines > MAX_BODY_LINES {
        add(
            Level::Warn,
            format!("SKILL.md body {lines} lines (>{MAX_BODY_LINES})"),
        );
    }
    if lines > STEPS_AFTER_LINES && !hit(&NUMBERED_STEP, &f.body) {
        add(Level::Warn, "long body but no numbered steps".to_owned());
    }

    match (f.text("updated"), f.text("created")) {
        (None, None) => add(
            Level::Warn,
            "no created:/updated: dates in frontmatter".to_owned(),
        ),
        (Some(updated), _) => {
            let day: String = updated.chars().take(10).collect();
            match IsoDate::parse(day).ok().and_then(|d| d.midnight()) {
                None => add(Level::Warn, format!("unparseable updated: {updated}")),
                Some(m) => {
                    let age = (today - m).whole_seconds().div_euclid(86_400);
                    if age > STALE_DAYS {
                        add(Level::Warn, format!("stale updated: {updated} ({age}d)"));
                    }
                }
            }
        }
        (None, Some(_)) => {}
    }

    if s.at.dir.join("references").exists() && !hit(&READ_FIRST, &f.body) {
        add(
            Level::Warn,
            "has references/ but no landmine marker in body".to_owned(),
        );
    }

    let mut files = repo::walk_files(&s.at.dir);
    files.sort();
    for p in files {
        let ext = p.extension().and_then(|e| e.to_str()).unwrap_or_default();
        if !SCANNED.contains(&ext) || exempt.contains(&rel(repo_dir, &p)) {
            continue;
        }
        let text = String::from_utf8_lossy(&fs::read(&p).unwrap_or_default()).into_owned();
        for (pattern, label) in SECRETS.iter() {
            if let Some(m) = pattern.find(&text) {
                let head: String = m.as_str().chars().take(10).collect();
                add(
                    Level::Error,
                    format!("{label} in {}: {head}…", rel(&s.at.dir, &p)),
                );
            }
        }
    }
    out
}

fn papercut_counts(repo_dir: &Path) -> Vec<(String, u64)> {
    let Ok(text) = fs::read_to_string(repo_dir.join("papercuts.md")) else {
        return Vec::new();
    };
    let mut order: Vec<(String, u64)> = Vec::new();
    let mut cur: Option<usize> = None;
    for line in text.split('\n') {
        if let Some(h) = line
            .strip_prefix("##")
            .filter(|h| h.starts_with([' ', '\t']) && !h.trim().is_empty())
        {
            let name = h.trim().to_owned();
            cur = Some(
                order
                    .iter()
                    .position(|(n, _)| *n == name)
                    .unwrap_or_else(|| {
                        order.push((name, 0));
                        order.len().saturating_sub(1)
                    }),
            );
        } else if line.starts_with("- [ ]")
            && let Some(e) = cur.and_then(|i| order.get_mut(i))
        {
            e.1 += 1;
        }
    }
    order
}

fn exempts(repo_dir: &Path) -> HashSet<String> {
    fs::read_to_string(repo_dir.join(".secrets-scan-exempts"))
        .unwrap_or_default()
        .split('\n')
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(str::to_owned)
        .collect()
}

/// `check`: the report text and whether any ERROR was found.
#[must_use]
pub fn check(repo_dir: &Path, used: &HashSet<String>, today: OffsetDateTime) -> (String, bool) {
    let all = repo::load_all(repo_dir);
    let always_on: Vec<&LoadedSkill> = all.iter().filter(|s| s.at.tier == Tier::AlwaysOn).collect();
    let desc_chars: u64 = always_on
        .iter()
        .map(|s| CharCount::of(&s.fm.description).get())
        .sum();
    let ex = exempts(repo_dir);
    let findings: Vec<Finding> = all
        .iter()
        .flat_map(|s| check_skill(s, repo_dir, today, &ex))
        .collect();
    let errors = findings.iter().filter(|f| f.level == Level::Error).count();
    let date = IsoDateLike(today);

    let mut o = String::new();
    let _ = writeln!(o, "== skills-doctor {date} ==");
    let _ = writeln!(
        o,
        "Always-on tier: {} skills, descriptions ≈{desc_chars} chars ≈{} est. tokens (session listing budget ≈{} tokens)",
        always_on.len(),
        TokenCount::from_chars(desc_chars),
        TokenCount::LISTING_BUDGET
    );
    let _ = writeln!(
        o,
        "Library tier: {} skills under library/",
        all.len() - always_on.len()
    );
    // Same order as the walk: always-on first, then library by domain.
    for f in &findings {
        let level = if f.level == Level::Error {
            "ERROR"
        } else {
            "WARN"
        };
        let _ = writeln!(o, "[{level}] {}: {}", f.skill, f.message);
    }
    if used.is_empty() {
        let _ = writeln!(
            o,
            "Usage: no data yet (install hooks/; the dead-skill list needs a few weeks of logs)"
        );
    } else {
        let mut dead: Vec<&str> = all
            .iter()
            .map(|s| s.at.name.as_str())
            .filter(|n| !used.contains(*n))
            .collect();
        if !dead.is_empty() {
            dead.sort_unstable();
            let more = if dead.len() > 15 { " …" } else { "" };
            let head: Vec<&str> = dead.iter().take(15).copied().collect();
            let _ = writeln!(
                o,
                "Dead-skill candidates (0 logged uses): {} → {}{more}",
                dead.len(),
                head.join(", ")
            );
            let _ = writeln!(o, "  ({DEAD_DAYS_NOTE})");
        }
    }
    let mut pc = papercut_counts(repo_dir);
    if !pc.is_empty() {
        let open: u64 = pc.iter().map(|(_, n)| n).sum();
        pc.sort_by_key(|e| std::cmp::Reverse(e.1));
        let top: Vec<String> = pc.iter().take(5).map(|(k, v)| format!("{k}:{v}")).collect();
        let _ = writeln!(o, "Papercuts open: {open} ({})", top.join(", "));
    }
    let _ = writeln!(
        o,
        "Summary: {errors} errors, {} warnings",
        findings.len() - errors
    );
    (o, errors > 0)
}

struct IsoDateLike(OffsetDateTime);

impl std::fmt::Display for IsoDateLike {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let d = self.0.date();
        write!(
            f,
            "{:04}-{:02}-{:02}",
            d.year(),
            u8::from(d.month()),
            d.day()
        )
    }
}

/// `index`: write `library/INDEX.md`; returns the number of library skills.
pub fn index(repo_dir: &Path, relative_paths: bool) -> std::io::Result<usize> {
    let lib = repo_dir.join("library");
    fs::create_dir_all(&lib)?;
    let mut lines = vec![
        "# Library — skills not listed in sessions".to_owned(),
        String::new(),
        "Scan this index when no always-on skill matches; Read the SKILL.md path and follow it."
            .to_owned(),
        String::new(),
    ];
    let skills: Vec<LoadedSkill> = repo::load_all(repo_dir)
        .into_iter()
        .filter(|s| s.at.tier == Tier::Library)
        .collect();
    for s in &skills {
        let path = if relative_paths {
            s.at.path.to_string()
        } else {
            s.at.dir.join("SKILL.md").to_string_lossy().into_owned()
        };
        let first = s.fm.description.split('\n').next().unwrap_or_default();
        lines.push(format!("- **{}** — {first}", s.at.name));
        lines.push(format!("  `{path}`"));
    }
    if skills.is_empty() {
        lines.push("(empty)".to_owned());
    }
    fs::write(lib.join("INDEX.md"), format!("{}\n", lines.join("\n")))?;
    Ok(skills.len())
}

/// Names in a usage log's text (last tab-separated field of each row).
pub fn usage_names(text: &str, into: &mut HashSet<String>) {
    for l in text.split('\n').filter(|l| l.contains('\t')) {
        into.insert(l.rsplit('\t').next().unwrap_or_default().to_owned());
    }
}
