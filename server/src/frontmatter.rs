//! A small reader for SKILL.md frontmatter. It handles exactly what skills
//! use: `key: value`, folded/literal block scalars (`>-`, `|`), and one level
//! of nested maps (`metadata:` → `  kind: map`). Anything else is ignored.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use regex::Regex;

use crate::api::{Kind, Status};
use crate::types::IsoDate;

/// A frontmatter value: a string or a one-level map.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    /// `key: text`, or a joined block scalar.
    Text(String),
    /// `key:` followed by indented `sub: text` lines.
    Map(BTreeMap<String, String>),
}

/// A parsed SKILL.md.
#[derive(Debug, Clone)]
pub struct SkillFile {
    /// Every key, lower-cased.
    pub raw: BTreeMap<String, Value>,
    /// Whether the file opened with a `---` fence.
    pub has_frontmatter: bool,
    /// Everything after the closing fence.
    pub body: String,
}

/// The fields skills-view reads, validated. Invalid fields read as absent.
#[derive(Debug, Clone, Default)]
pub struct Frontmatter {
    /// `description:` (empty when missing).
    pub description: String,
    /// `created:`.
    pub created: Option<IsoDate>,
    /// `updated:`.
    pub updated: Option<IsoDate>,
    /// `metadata.kind`.
    pub kind: Option<Kind>,
    /// `metadata.status`.
    pub status: Option<Status>,
}

static FENCE: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^---\s*\n((?s:.*?))\n---\s*\n").ok());
static KEY: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"^([A-Za-z_-]+):\s*(.*)$").ok());
static NESTED: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^\s+([A-Za-z_-]+):\s*(.*)$").ok());
const BLOCK: [&str; 6] = [">", ">-", "|", "|-", ">+", "|+"];

fn unquote(s: &str) -> String {
    s.trim().trim_matches(|c| c == '\'' || c == '"').to_owned()
}

fn indented(line: &str) -> bool {
    line.starts_with(' ') || line.starts_with('\t')
}

fn key_value<'a>(re: &LazyLock<Option<Regex>>, line: &'a str) -> Option<(String, &'a str)> {
    let caps = re.as_ref()?.captures(line)?;
    Some((caps.get(1)?.as_str().to_lowercase(), caps.get(2)?.as_str()))
}

/// Split a SKILL.md into frontmatter and body.
#[must_use]
pub fn parse(text: &str) -> SkillFile {
    let Some(caps) = FENCE.as_ref().and_then(|re| re.captures(text)) else {
        return SkillFile {
            raw: BTreeMap::new(),
            has_frontmatter: false,
            body: text.to_owned(),
        };
    };
    let (Some(whole), Some(block)) = (caps.get(0), caps.get(1)) else {
        return SkillFile {
            raw: BTreeMap::new(),
            has_frontmatter: false,
            body: text.to_owned(),
        };
    };
    let lines: Vec<&str> = block.as_str().split('\n').collect();
    let mut raw = BTreeMap::new();
    let mut i = 0;
    while let Some(line) = lines.get(i) {
        i += 1;
        let Some((key, first)) = key_value(&KEY, line) else {
            continue;
        };
        let first = first.trim();
        if BLOCK.contains(&first) {
            let mut parts = Vec::new();
            while let Some(l) = lines.get(i) {
                if !indented(l) && !l.trim().is_empty() {
                    break;
                }
                if !l.trim().is_empty() {
                    parts.push(l.trim());
                }
                i += 1;
            }
            raw.insert(key, Value::Text(parts.join(" ")));
        } else if first.is_empty() {
            let mut sub = BTreeMap::new();
            while let Some(l) = lines.get(i).filter(|l| indented(l)) {
                if let Some((k, v)) = key_value(&NESTED, l) {
                    sub.insert(k, unquote(v));
                }
                i += 1;
            }
            raw.insert(
                key,
                if sub.is_empty() {
                    Value::Text(String::new())
                } else {
                    Value::Map(sub)
                },
            );
        } else {
            raw.insert(key, Value::Text(unquote(first)));
        }
    }
    SkillFile {
        raw,
        has_frontmatter: true,
        body: text.get(whole.end()..).unwrap_or_default().to_owned(),
    }
}

impl SkillFile {
    /// A top-level text field.
    #[must_use]
    pub fn text(&self, key: &str) -> Option<&str> {
        match self.raw.get(key) {
            Some(Value::Text(s)) => Some(s),
            _ => None,
        }
    }

    /// A `metadata.<key>` field.
    #[must_use]
    pub fn meta(&self, key: &str) -> Option<&str> {
        match self.raw.get("metadata") {
            Some(Value::Map(m)) => m.get(key).map(String::as_str),
            _ => None,
        }
    }

    /// The validated fields.
    #[must_use]
    pub fn frontmatter(&self) -> Frontmatter {
        Frontmatter {
            description: self.text("description").unwrap_or_default().to_owned(),
            created: self.text("created").and_then(|s| IsoDate::parse(s).ok()),
            updated: self.text("updated").and_then(|s| IsoDate::parse(s).ok()),
            kind: self.meta("kind").and_then(Kind::declared),
            status: match self.meta("status") {
                Some("active") => Some(Status::Active),
                Some("stale") => Some(Status::Stale),
                _ => None,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOC: &str = "---\nname: deploy-runbook\ndescription: >-\n  Diagnose a failed\n  rollout.\nmetadata:\n  kind: runbook\n  status: stale\ncreated: 2026-11-30\nupdated: not-a-date\n---\n\n# Body\nline\n";

    #[test]
    fn reads_block_scalars_maps_and_body() {
        let f = parse(DOC);
        assert!(f.has_frontmatter);
        assert_eq!(f.text("description"), Some("Diagnose a failed rollout."));
        assert_eq!(f.meta("kind"), Some("runbook"));
        // `\s*` after the closing fence swallows the blank line (same as the Python original).
        assert_eq!(f.body, "# Body\nline\n");
    }

    #[test]
    fn invalid_fields_read_as_absent() {
        let fm = parse(DOC).frontmatter();
        assert_eq!(fm.kind, Some(Kind::Runbook));
        assert_eq!(fm.status, Some(Status::Stale));
        assert_eq!(fm.created.map(String::from).as_deref(), Some("2026-11-30"));
        assert!(fm.updated.is_none());
    }

    #[test]
    fn no_fence_is_body_only() {
        assert!(!parse("# hi\n").has_frontmatter);
    }
}
