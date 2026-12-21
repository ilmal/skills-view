//! Everything the workspace can show is addressed by its URL: the view in the
//! path, the rest in the query string. Parsing is total: unknown or invalid
//! parameters fall back to their defaults, so any URL renders.

use std::collections::{BTreeSet, HashMap};
use std::fmt::Write as _;

use crate::api::Kind;
use crate::types::{ShortSessionId, SkillName};

/// The four editor views.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    /// The knowledge tree.
    Map,
    /// Real sessions.
    Traces,
    /// The always-on listing against its budget.
    Context,
    /// The table.
    Inventory,
    /// The skill-navigator's health and picks.
    Navigator,
}

impl View {
    /// All views, in tab order.
    pub const ALL: [Self; 5] = [
        Self::Map,
        Self::Traces,
        Self::Context,
        Self::Inventory,
        Self::Navigator,
    ];

    /// Path segment.
    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::Map => "map",
            Self::Traces => "traces",
            Self::Context => "context",
            Self::Inventory => "inventory",
            Self::Navigator => "navigator",
        }
    }

    /// From a path segment; empty is the map.
    #[must_use]
    pub fn from_slug(s: &str) -> Option<Self> {
        match s {
            "" | "map" => Some(Self::Map),
            _ => Self::ALL.into_iter().find(|v| v.slug() == s),
        }
    }
}

/// How the map groups entries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    /// By `metadata.kind`.
    Kind,
    /// By library domain.
    Area,
}

/// Map geometry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    /// Left to right.
    Tree,
    /// Rings around the root.
    Radial,
}

/// Inventory sort column.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortKey {
    /// Entry name.
    Name,
    /// Kind order.
    Kind,
    /// Area order.
    Area,
    /// Body lines.
    Lines,
    /// Listing tokens.
    Tokens,
    /// Reference files.
    Refs,
    /// Checks.
    Checks,
    /// Links in + out.
    Links,
    /// Sessions that touched it.
    Seen,
}

impl SortKey {
    /// Every column, in table order.
    pub const ALL: [Self; 9] = [
        Self::Name,
        Self::Kind,
        Self::Area,
        Self::Lines,
        Self::Tokens,
        Self::Refs,
        Self::Checks,
        Self::Links,
        Self::Seen,
    ];

    /// Query value.
    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::Name => "name",
            Self::Kind => "type",
            Self::Area => "area",
            Self::Lines => "lines",
            Self::Tokens => "tok",
            Self::Refs => "refs",
            Self::Checks => "chk",
            Self::Links => "links",
            Self::Seen => "seen",
        }
    }

    /// Text columns sort ascending first; numbers descending.
    #[must_use]
    pub const fn ascending_first(self) -> bool {
        matches!(self, Self::Name | Self::Kind | Self::Area)
    }
}

/// Call-type filter for a trace's raw ledger.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallFilter {
    /// Everything.
    All,
    /// Skill invocations plus reads of skills-repo files.
    Skills,
    /// File reads outside the skills repo.
    Reads,
    /// Grep / Glob.
    Search,
    /// `Task` / `Agent` launches.
    Subagents,
    /// `WebFetch` / `WebSearch`.
    Web,
    /// Bash.
    Bash,
    /// Edits and the rest.
    Other,
}

impl CallFilter {
    /// Every filter, in chip order.
    pub const ALL: [Self; 8] = [
        Self::All,
        Self::Skills,
        Self::Reads,
        Self::Search,
        Self::Subagents,
        Self::Web,
        Self::Bash,
        Self::Other,
    ];

    /// Query value.
    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Skills => "skills",
            Self::Reads => "reads",
            Self::Search => "search",
            Self::Subagents => "subs",
            Self::Web => "web",
            Self::Bash => "bash",
            Self::Other => "other",
        }
    }

    /// Chip label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Skills => "Skills",
            Self::Reads => "Reads",
            Self::Search => "Search",
            Self::Subagents => "Subagents",
            Self::Web => "Web",
            Self::Bash => "Bash",
            Self::Other => "Edits",
        }
    }

    /// From a query value; junk falls back to `All`.
    #[must_use]
    pub fn parse(s: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|f| f.slug() == s)
            .unwrap_or(Self::All)
    }
}

/// The parsed URL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ui {
    /// Which editor view.
    pub view: View,
    /// Selected entry.
    pub sel: Option<SkillName>,
    /// Map grouping.
    pub group: Group,
    /// Map geometry.
    pub layout: Layout,
    /// Draw cross-links.
    pub links: bool,
    /// Draw reference files.
    pub refs: bool,
    /// Draw trace visit counts.
    pub heat: bool,
    /// Kinds hidden on the map.
    pub hide: BTreeSet<Kind>,
    /// Folded map groups.
    pub fold: BTreeSet<String>,
    /// Map search.
    pub q: String,
    /// Explorer filter.
    pub exq: String,
    /// Selected session.
    pub trace: Option<ShortSessionId>,
    /// Replay step; `None` is the last.
    pub step: Option<usize>,
    /// Expanded turn in the raw ledger.
    pub turn: Option<usize>,
    /// Raw-ledger call filter.
    pub tf: CallFilter,
    /// Subagent whose own ledger is shown.
    pub sub: Option<String>,
    /// Inventory sort.
    pub sort: SortKey,
    /// Inventory sort direction.
    pub desc: bool,
    /// Showcase filter (from the cookie, not the URL).
    pub baby: bool,
}

impl Default for Ui {
    fn default() -> Self {
        Self {
            view: View::Map,
            sel: None,
            group: Group::Kind,
            layout: Layout::Tree,
            links: true,
            refs: true,
            heat: false,
            hide: BTreeSet::new(),
            fold: BTreeSet::new(),
            q: String::new(),
            exq: String::new(),
            trace: None,
            step: None,
            turn: None,
            tf: CallFilter::All,
            sub: None,
            sort: SortKey::Kind,
            desc: false,
            baby: true,
        }
    }
}

fn flag(q: &HashMap<String, String>, k: &str, default: bool) -> bool {
    match q.get(k).map(String::as_str) {
        Some("1" | "on") => true,
        Some("0" | "off") => false,
        _ => default,
    }
}

fn list(q: &HashMap<String, String>, k: &str) -> impl Iterator<Item = String> {
    q.get(k)
        .map_or_else(Vec::new, |v| {
            v.split(',')
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .collect()
        })
        .into_iter()
}

impl Ui {
    /// From the view slug, the query map and the baby cookie.
    #[must_use]
    pub fn parse(view: View, q: &HashMap<String, String>, baby: bool) -> Self {
        let d = Self::default();
        let sort = q
            .get("sort")
            .and_then(|s| SortKey::ALL.into_iter().find(|k| k.slug() == s))
            .unwrap_or(d.sort);
        Self {
            view,
            sel: q.get("sel").and_then(|s| SkillName::parse(s.as_str()).ok()),
            group: if q.get("group").map(String::as_str) == Some("area") {
                Group::Area
            } else {
                Group::Kind
            },
            layout: if q.get("layout").map(String::as_str) == Some("radial") {
                Layout::Radial
            } else {
                Layout::Tree
            },
            links: flag(q, "links", d.links),
            refs: flag(q, "refs", d.refs),
            heat: flag(q, "heat", d.heat),
            hide: list(q, "hide")
                .filter_map(|k| {
                    Kind::DECLARABLE
                        .into_iter()
                        .chain([Kind::Unset])
                        .find(|x| x.as_str() == k)
                })
                .collect(),
            fold: list(q, "fold").collect(),
            q: q.get("q")
                .cloned()
                .unwrap_or_default()
                .chars()
                .take(80)
                .collect(),
            exq: q
                .get("exq")
                .cloned()
                .unwrap_or_default()
                .chars()
                .take(80)
                .collect(),
            trace: q
                .get("trace")
                .and_then(|s| ShortSessionId::parse(s.as_str()).ok()),
            step: q.get("step").and_then(|s| s.parse().ok()),
            turn: q.get("turn").and_then(|s| s.parse().ok()),
            tf: q
                .get("tf")
                .map_or(CallFilter::All, |s| CallFilter::parse(s)),
            sub: q
                .get("sub")
                .map(|s| s.chars().take(64).collect::<String>())
                .filter(|s| s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')),
            sort,
            desc: q
                .get("dir")
                .map_or(!sort.ascending_first(), |d| d == "desc"),
            baby,
        }
    }

    /// A copy with one change.
    #[must_use]
    pub fn with(&self, f: impl FnOnce(&mut Self)) -> Self {
        let mut u = self.clone();
        f(&mut u);
        u
    }

    /// The non-default parameters of this state, in a stable order.
    #[must_use]
    pub fn pairs(&self) -> Vec<(&'static str, String)> {
        let d = Self::default();
        let mut p: Vec<(&'static str, String)> = Vec::new();
        if let Some(s) = &self.sel {
            p.push(("sel", s.to_string()));
        }
        if self.group != d.group {
            p.push(("group", "area".to_owned()));
        }
        if self.layout != d.layout {
            p.push(("layout", "radial".to_owned()));
        }
        for (k, v, dv) in [
            ("links", self.links, d.links),
            ("refs", self.refs, d.refs),
            ("heat", self.heat, d.heat),
        ] {
            if v != dv {
                p.push((k, if v { "1" } else { "0" }.to_owned()));
            }
        }
        if !self.hide.is_empty() {
            p.push((
                "hide",
                self.hide
                    .iter()
                    .map(|k| k.as_str())
                    .collect::<Vec<_>>()
                    .join(","),
            ));
        }
        if !self.fold.is_empty() {
            p.push((
                "fold",
                self.fold.iter().cloned().collect::<Vec<_>>().join(","),
            ));
        }
        if !self.q.is_empty() {
            p.push(("q", self.q.clone()));
        }
        if !self.exq.is_empty() {
            p.push(("exq", self.exq.clone()));
        }
        if let Some(t) = &self.trace {
            p.push(("trace", t.to_string()));
        }
        if let Some(s) = self.step {
            p.push(("step", s.to_string()));
        }
        if let Some(t) = self.turn {
            p.push(("turn", t.to_string()));
        }
        if self.tf != CallFilter::All {
            p.push(("tf", self.tf.slug().to_owned()));
        }
        if let Some(s) = &self.sub {
            p.push(("sub", s.clone()));
        }
        if self.sort != d.sort || self.desc == self.sort.ascending_first() {
            p.push(("sort", self.sort.slug().to_owned()));
            p.push(("dir", if self.desc { "desc" } else { "asc" }.to_owned()));
        }
        p
    }

    /// The query string for this state, defaults omitted, with a leading `?` (or empty).
    #[must_use]
    pub fn query(&self) -> String {
        let p = self.pairs();
        if p.is_empty() {
            return String::new();
        }
        let mut out = String::from("?");
        for (i, (k, v)) in p.iter().enumerate() {
            if i > 0 {
                out.push('&');
            }
            let _ = write!(out, "{k}={}", encode(v));
        }
        out
    }

    /// Link to `view` with this state: `<base>/<view>?…`.
    #[must_use]
    pub fn href(&self, base: &str, view: View) -> String {
        format!("{base}/{}{}", view.slug(), self.query())
    }

    /// Link to this state's own view.
    #[must_use]
    pub fn here(&self, base: &str) -> String {
        self.href(base, self.view)
    }
}

/// Percent-encode a query value (RFC 3986 unreserved characters pass through).
#[must_use]
pub fn encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~' | b':' | b',') {
            out.push(char::from(b));
        } else {
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn q(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect()
    }

    #[test]
    fn round_trips_through_the_query() {
        let u = Ui::parse(
            View::Map,
            &q(&[
                ("sel", "release-review"),
                ("group", "area"),
                ("refs", "0"),
                ("hide", "gotcha,map"),
                ("q", "a b&c"),
            ]),
            true,
        );
        let again = Ui::parse(View::Map, &parse_query(&u.query()), true);
        assert_eq!(u, again);
        assert_eq!(Ui::default().query(), "");
    }

    #[test]
    fn junk_falls_back_to_defaults() {
        let u = Ui::parse(
            View::Map,
            &q(&[
                ("sel", "../x"),
                ("step", "-3"),
                ("sort", "nope"),
                ("hide", "bogus"),
            ]),
            false,
        );
        assert!(u.sel.is_none() && u.step.is_none() && u.hide.is_empty());
        assert_eq!(u.sort, SortKey::Kind);
    }

    fn parse_query(s: &str) -> HashMap<String, String> {
        s.trim_start_matches('?')
            .split('&')
            .filter_map(|kv| kv.split_once('='))
            .map(|(k, v)| (k.to_owned(), decode(v)))
            .collect()
    }

    fn decode(s: &str) -> String {
        let b = s.as_bytes();
        let mut out = Vec::new();
        let mut i = 0;
        while let Some(&c) = b.get(i) {
            if c == b'%'
                && let Some(h) = b
                    .get(i + 1..i + 3)
                    .and_then(|h| std::str::from_utf8(h).ok())
                    .and_then(|h| u8::from_str_radix(h, 16).ok())
            {
                out.push(h);
                i += 3;
                continue;
            }
            out.push(c);
            i += 1;
        }
        String::from_utf8_lossy(&out).into_owned()
    }
}
