//! Small shared pieces: kind glyphs, headers, links, class constants.
//! Tailwind scans this file, so every class is a complete literal.

use maud::{Markup, PreEscaped, html};

use super::Cx;
use super::ui::View;
use crate::api::Kind;
use crate::types::SkillName;

/// Card surface.
pub const CARD: &str = "bg-p1 border border-ln rounded";
/// Card heading.
pub const SH: &str = "text-[13px] font-semibold px-4 pt-3 m-0 text-ink";
/// Card subheading.
pub const SHS: &str = "text-[13px] text-ink3 px-4 pt-0.5 pb-2.5 m-0";
/// Section label inside panels.
pub const SEC: &str = "text-xs font-semibold text-ink3 mt-[18px] mb-2";
/// Entry chip (link).
pub const CHIP: &str = "inline-flex items-center gap-1.5 border border-ln bg-p2 rounded-[5px] px-2 py-[3px] min-h-[30px] font-mono text-xs text-ink no-underline hover:border-acc hover:text-acc2";
/// Key/value list.
pub const KVS: &str = "grid grid-cols-[max-content_minmax(0,1fr)] gap-x-3.5 gap-y-[7px] text-[13px] m-0 [&_dt]:text-ink3 [&_dd]:m-0 [&_dd]:font-mono [&_dd]:text-[12.5px] [&_dd]:[overflow-wrap:anywhere]";
/// Bar row (name, bar, value).
pub const ROW: &str = "grid grid-cols-[minmax(0,1fr)_minmax(40px,80px)_68px] gap-2.5 items-center px-2 py-[5px] rounded-[5px] font-mono text-[12.5px] text-ink2 no-underline hover:bg-p2 hover:text-ink";
/// Muted small paragraph.
pub const NOTE: &str = "text-[13px] text-ink3 m-0";

/// The kind glyph: a square for skills, a dot for everything else.
#[must_use]
pub fn glyph(k: Kind, size: u8) -> Markup {
    let shape = if k == Kind::Skill {
        "rounded-[1.5px]"
    } else {
        "rounded-full"
    };
    html! {
        i class={"inline-block flex-none " (shape)}
          style={"background:" (k.color()) ";width:" (size) "px;height:" (size) "px"} {}
    }
}

/// Kind tag: glyph + label.
#[must_use]
pub fn kind_tag(k: Kind) -> Markup {
    let ink = if k == Kind::Skill {
        "text-[#8cc4ff]"
    } else {
        "text-ink2"
    };
    html! { span class={"inline-flex items-center gap-1.5 text-[12.5px] whitespace-nowrap " (ink)} { (glyph(k, 8)) (k.label()) } }
}

/// The skills-view logo.
#[must_use]
pub fn logo(size: u8) -> Markup {
    html! {
        svg viewBox="0 0 32 32" width=(size) height=(size) aria-hidden="true" class="flex-none block" {
            rect width="32" height="32" rx="7" fill="#0f0f0f" stroke="#3c3c3c" {}
            g fill="none" stroke="#6e7681" stroke-width="1.6" stroke-linecap="round" {
                path d="M8 16C14 16 13 7 20 7" {} path d="M8 16C14 16 14 13 20 13" {}
                path d="M8 16C14 16 14 19 20 19" {} path d="M8 16C14 16 13 25 20 25" {}
            }
            circle cx="8" cy="16" r="3.4" fill="#e6e6e6" {}
            rect x="19" y="4.2" width="5.6" height="5.6" rx="1.2" fill="#3794ff" {}
            circle cx="22" cy="13" r="2.9" fill="#3fae96" {}
            circle cx="22" cy="19" r="2.9" fill="#c99a1c" {}
            circle cx="22" cy="25" r="2.9" fill="#b180d7" {}
        }
    }
}

/// The logo as a data-URI favicon.
pub const FAVICON: &str = "data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 32 32'%3E%3Crect width='32' height='32' rx='7' fill='%230f0f0f' stroke='%233c3c3c'/%3E%3Cg fill='none' stroke='%236e7681' stroke-width='1.6' stroke-linecap='round'%3E%3Cpath d='M8 16C14 16 13 7 20 7'/%3E%3Cpath d='M8 16C14 16 14 13 20 13'/%3E%3Cpath d='M8 16C14 16 14 19 20 19'/%3E%3Cpath d='M8 16C14 16 13 25 20 25'/%3E%3C/g%3E%3Ccircle cx='8' cy='16' r='3.4' fill='%23e6e6e6'/%3E%3Crect x='19' y='4.2' width='5.6' height='5.6' rx='1.2' fill='%233794ff'/%3E%3Ccircle cx='22' cy='13' r='2.9' fill='%233fae96'/%3E%3Ccircle cx='22' cy='19' r='2.9' fill='%23c99a1c'/%3E%3Ccircle cx='22' cy='25' r='2.9' fill='%23b180d7'/%3E%3C/svg%3E";

/// Figure: value over label.
pub struct Fig {
    /// The number.
    pub value: String,
    /// What it counts.
    pub label: &'static str,
    /// Text colour class.
    pub tone: &'static str,
}

/// A plain figure.
#[must_use]
pub fn fig(value: &impl ToString, label: &'static str) -> Fig {
    Fig {
        value: value.to_string(),
        label,
        tone: "text-ink",
    }
}

/// The editor header: breadcrumb, headline, lede, figures.
#[must_use]
pub fn head(crumb: &str, h1: &str, lede: &Markup, figs: &[Fig]) -> Markup {
    html! {
        header class="flex flex-wrap items-end justify-between gap-x-6 gap-y-2.5 px-7 pt-[22px] pb-3.5 max-[600px]:px-4 max-[600px]:pt-4" {
            div {
                div class="font-mono text-[12.5px] text-ink3 mb-2" { (super::model::ROOT) " › " (crumb) }
                h1 class="font-semibold text-[clamp(22px,2.4vw,30px)] leading-[1.15] tracking-[-0.02em] m-0 max-w-[34ch] [text-wrap:balance] text-ink" { (h1) }
                p class="mt-1.5 mb-0 text-ink2 max-w-[76ch] text-[14.5px] [&_code]:font-mono [&_code]:text-[13px]" { (lede) }
            }
            div class="flex gap-[22px] flex-wrap max-[600px]:gap-3.5" {
                @for f in figs {
                    div {
                        div class={"font-mono font-medium text-[22px] leading-[1.1] whitespace-nowrap " (f.tone)} { (f.value) }
                        div class="text-[12.5px] text-ink3 mt-1 whitespace-nowrap" { (f.label) }
                    }
                }
            }
        }
    }
}

/// A link that selects an entry (and keeps the current view).
#[must_use]
pub fn sel_href(cx: &Cx<'_>, n: &SkillName) -> String {
    cx.ui.with(|u| u.sel = Some(n.clone())).here(cx.base)
}

/// A chip linking to an entry.
#[must_use]
pub fn entry_chip(cx: &Cx<'_>, n: &SkillName, note: &str) -> Markup {
    let k = cx.m.get(n).map_or(Kind::Unset, super::model::Entry::kind);
    html! {
        a class=(CHIP) href=(sel_href(cx, n)) data-sel=(n) {
            (glyph(k, 8)) (n)
            @if !note.is_empty() { small class="text-ink3 ml-1 font-sans" { (note) } }
        }
    }
}

/// A row with a proportional bar.
#[must_use]
pub fn bar_row(
    cx: &Cx<'_>,
    n: &SkillName,
    pct: f64,
    value: &str,
    warn: bool,
    compact: bool,
) -> Markup {
    let k = cx.m.get(n).map_or(Kind::Unset, super::model::Entry::kind);
    let cols = if compact {
        "grid-cols-[minmax(0,1fr)_44px_22px]"
    } else {
        ""
    };
    let fill = if warn {
        "var(--color-warn)"
    } else if compact {
        "var(--color-acc2)"
    } else {
        "var(--color-ink3)"
    };
    html! {
        a class={(ROW) " " (cols)} href=(sel_href(cx, n)) data-sel=(n) {
            span class="truncate flex items-center gap-1.5" { (glyph(k, 8)) (n) }
            span class="h-1.5 rounded-[3px] bg-p3 relative" {
                i class="absolute inset-y-0 left-0 rounded-[3px]" style={"width:" (super::geom::n(pct)) "%;background:" (fill)} {}
            }
            span class={"text-right whitespace-nowrap " (if warn { "text-warn" } else { "" })} { (value) }
        }
    }
}

/// An icon for the HUD.
#[must_use]
pub fn icon(name: &str) -> Markup {
    let body = match name {
        "files" => r#"<path d="M2 3.5h4l1.5 1.5H14v7.5H2z"/>"#,
        "first" => r#"<path d="M4 3v10M12.5 3.5 6.5 8l6 4.5z" fill="currentColor"/>"#,
        "prev" => r#"<path d="M11.5 3.5 5 8l6.5 4.5z" fill="currentColor"/>"#,
        "next" => r#"<path d="M4.5 3.5 11 8l-6.5 4.5z" fill="currentColor"/>"#,
        "last" => r#"<path d="M12 3v10M3.5 3.5l6 4.5-6 4.5z" fill="currentColor"/>"#,
        _ => r#"<rect x="2" y="2.5" width="12" height="11" rx="1"/><path d="M10 2.5v11"/>"#,
    };
    html! {
        svg viewBox="0 0 16 16" width="15" height="15" fill="none" stroke="currentColor" stroke-width="1.4" aria-hidden="true" {
            (PreEscaped(body))
        }
    }
}

/// Tab label for a view.
#[must_use]
pub const fn tab(v: View) -> (&'static str, &'static str) {
    match v {
        View::Map => ("Map", "tree"),
        View::Traces => ("Traces", "sessions"),
        View::Context => ("Context", "tokens"),
        View::Inventory => ("Inventory", "table"),
        View::Navigator => ("Navigator", "picks"),
    }
}
