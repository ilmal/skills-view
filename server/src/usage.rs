//! The usage log written by `hooks/skill-usage-log.sh`:
//!   `<ts> TAB <host> TAB <session8> TAB <kind> TAB <skill>`  (current)
//!   `<ts> TAB <host> TAB <kind> TAB <skill>`                  (legacy, no session)
//! Lines that do not parse are skipped. Also reads showcase.json.

use std::fs;
use std::path::Path;

use serde::Deserialize;

use crate::api::{UsageKind, Visibility};
use crate::types::{HostName, IsoTimestamp, ShortSessionId, SkillName};

/// One logged use.
#[derive(Debug, Clone)]
pub struct UsageRow {
    /// When.
    pub ts: IsoTimestamp,
    /// Machine.
    pub host: HostName,
    /// Invoke or library read.
    pub kind: UsageKind,
    /// Skill.
    pub name: SkillName,
    /// Session, when logged.
    pub session: Option<ShortSessionId>,
}

fn kind(s: &str) -> Option<UsageKind> {
    match s {
        "invoke" => Some(UsageKind::Invoke),
        "read-library" => Some(UsageKind::ReadLibrary),
        _ => None,
    }
}

fn row(line: &str) -> Option<UsageRow> {
    let p: Vec<&str> = line.split('\t').collect();
    let (ts, host, session, k, name) = match p.as_slice() {
        [ts, host, session, k, name] => (
            *ts,
            *host,
            Some(*session).filter(|s| !s.is_empty()),
            *k,
            *name,
        ),
        [ts, host, k, name] => (*ts, *host, None, *k, *name),
        _ => return None,
    };
    let session = match session {
        Some(s) => Some(ShortSessionId::parse(s).ok()?),
        None => None,
    };
    Some(UsageRow {
        ts: IsoTimestamp::parse(ts).ok()?,
        host: HostName::parse(host).ok()?,
        kind: kind(k)?,
        name: SkillName::parse(name).ok()?,
        session,
    })
}

/// All parseable rows, in file order. A missing log reads as empty.
#[must_use]
pub fn read(path: Option<&Path>) -> Vec<UsageRow> {
    let Some(p) = path else { return Vec::new() };
    let text = fs::read(p).map_or_default(|b| String::from_utf8_lossy(&b).into_owned());
    text.split('\n').filter_map(row).collect()
}

/// showcase.json: the baby-mode allow-list. A display filter, not access control.
#[derive(Debug, Default, Deserialize)]
pub struct Showcase {
    #[serde(default)]
    skills: Vec<String>,
    #[serde(default)]
    prefixes: Vec<String>,
    #[serde(default)]
    personal: Vec<String>,
}

impl Showcase {
    /// Read showcase.json; missing or invalid reads as empty (everything unclassified).
    #[must_use]
    pub fn read(path: Option<&Path>) -> Self {
        path.and_then(|p| fs::read(p).ok())
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    /// Where a skill falls.
    #[must_use]
    pub fn visibility(&self, name: &SkillName) -> Visibility {
        let n = name.as_str();
        if self.skills.iter().any(|s| s == n)
            || self.prefixes.iter().any(|p| n.starts_with(p.as_str()))
        {
            Visibility::Public
        } else if self.personal.iter().any(|s| s == n) {
            Visibility::Personal
        } else {
            Visibility::Unclassified
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_current_and_legacy() {
        let r = row("2026-12-01T10:00:00Z\tlaptop\tabcdef12\tinvoke\tlint-rules");
        assert!(r.is_some_and(|r| r.session.is_some()));
        assert!(row("2026-12-01T10:00:00Z\tlaptop\tread-library\tlint-rules").is_some());
        assert!(
            row("2026-12-01T10:00:00Z\tlaptop\t\tinvoke\tmattpocock-skills:grilling").is_some()
        );
        assert!(row("garbage").is_none());
        assert!(row("2026-12-01T10:00:00Z\tlaptop\tabcdef12\tnope\tx").is_none());
    }
}
