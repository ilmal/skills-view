//! Descriptions rendered with light inline markup: `[[links]]`, `code`,
//! "quoted triggers", and issue/date numbers. Built from tokens, so every
//! piece of text is escaped by the template engine.

use std::sync::LazyLock;

use maud::{Markup, html};

use super::Cx;
use super::parts::sel_href;
use crate::types::SkillName;

static TOKEN: LazyLock<Option<regex::Regex>> = LazyLock::new(|| {
    regex::Regex::new(r#"\[\[(?P<wiki>[^\]]+)\]\]|`(?P<code>[^`]+)`|"(?P<q>[^"]{2,80}?)"|(?P<num>PR #\d+|#\d{3,5}|\b\d{4}-\d{2}-\d{2}\b)"#).ok()
});

/// One piece of a description.
#[derive(Debug, PartialEq, Eq)]
pub enum Piece<'a> {
    /// Plain text.
    Text(&'a str),
    /// `[[name]]`.
    Wiki(&'a str),
    /// `` `code` ``.
    Code(&'a str),
    /// `"phrase"`.
    Quote(&'a str),
    /// `PR #12`, `#1234`, `2026-12-01`.
    Num(&'a str),
}

/// Split a description into pieces.
#[must_use]
pub fn pieces(s: &str) -> Vec<Piece<'_>> {
    let mut out = Vec::new();
    let Some(re) = TOKEN.as_ref() else {
        return vec![Piece::Text(s)];
    };
    let mut at = 0;
    for c in re.captures_iter(s) {
        let Some(m) = c.get(0) else { continue };
        if m.start() > at {
            out.push(Piece::Text(s.get(at..m.start()).unwrap_or_default()));
        }
        let p = if let Some(x) = c.name("wiki") {
            Piece::Wiki(x.as_str())
        } else if let Some(x) = c.name("code") {
            Piece::Code(x.as_str())
        } else if let Some(x) = c.name("q") {
            Piece::Quote(x.as_str())
        } else {
            Piece::Num(m.as_str())
        };
        out.push(p);
        at = m.end();
    }
    if at < s.len() {
        out.push(Piece::Text(s.get(at..).unwrap_or_default()));
    }
    out
}

/// A description as inline markup.
#[must_use]
pub fn inline(cx: &Cx<'_>, s: &str) -> Markup {
    html! {
        @for p in pieces(s) {
            @match p {
                Piece::Text(t) => (t),
                Piece::Wiki(n) => {
                    @match SkillName::parse(n).ok().filter(|n| cx.m.get(n).is_some()) {
                        Some(n) => a class="text-acc underline underline-offset-[3px] font-mono" href=(sel_href(cx, &n)) data-sel=(n) { (n) },
                        None => span class="font-mono text-[.92em] text-ink2" { (n) },
                    }
                }
                Piece::Code(c) => code class="font-mono text-[.9em] bg-p3 rounded px-1 py-px [overflow-wrap:anywhere]" { (c) },
                Piece::Quote(q) => q class="[quotes:none] text-[#ce9178] font-mono text-[.92em] before:content-['\"'] after:content-['\"']" { (q) },
                Piece::Num(n) => span class="font-mono text-[.92em] text-ink2" { (n) },
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_markup() {
        let p = pieces(r#"Use when asked "review this" — see [[lint-rules]], `x<y>`, PR #12."#);
        assert!(p.contains(&Piece::Quote("review this")));
        assert!(p.contains(&Piece::Wiki("lint-rules")));
        assert!(p.contains(&Piece::Code("x<y>")));
        assert!(p.contains(&Piece::Num("PR #12")));
        assert_eq!(pieces("plain"), vec![Piece::Text("plain")]);
    }
}
