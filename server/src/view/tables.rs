//! The context and inventory views.

use std::cmp::Ordering;

use maud::{Markup, html};

use super::Cx;
use super::geom::{n, squarify};
use super::model::{Entry, RULE, fmt, k1, num, ratio};
use super::parts::{CARD, Fig, SH, SHS, bar_row, fig, glyph, head, kind_tag, sel_href};
use super::ui::SortKey;
use crate::api::Kind;

const TM_W: f64 = 330.0;
const TM_H: f64 = 380.0;

/// The context view: listing cost against the budget.
#[must_use]
pub fn context(cx: &Cx<'_>) -> Markup {
    let m = cx.m;
    let total = m.context.total_tokens_est.get();
    let budget = m.context.budget_tokens.get();
    let visible = m.visible_tokens();
    let shown = m.all.iter().filter(|e| e.tok > 0).count();
    let hidden = usize::try_from(m.context.count)
        .unwrap_or(0)
        .saturating_sub(shown);
    let scale = total.max(budget).max(1);
    let kb_tok: u64 = m
        .all
        .iter()
        .filter(|e| e.kind().is_knowledge())
        .map(|e| e.tok)
        .sum();
    let mut longest: Vec<&Entry> = m.all.iter().collect();
    longest.sort_by_key(|e| std::cmp::Reverse(e.lines()));
    longest.truncate(12);
    let top_lines = longest.first().map_or(1, |e| e.lines()).max(1);
    let over_rule = m.all.iter().filter(|e| e.lines() > RULE).count();
    let mut items: Vec<&Entry> = m.all.iter().filter(|e| e.tok > 0).collect();
    items.sort_by_key(|e| std::cmp::Reverse(e.tok));
    let rects = squarify(
        &items.iter().map(|e| num(e.tok)).collect::<Vec<_>>(),
        TM_W,
        TM_H,
    );
    let pct = |v: u64| n(100.0 * ratio(v, scale));
    let lede = html! {
        "Every always-on entry's description sits in every session, skills and knowledge alike, budgeted at 1% of a 200k context (" (fmt(budget)) " tok). On overflow Claude Code silently drops the least-invoked. "
        (m.context.count) " of " (m.total) " entries are always-on; the rest live in library/ and cost nothing until read."
    };
    let figs = [
        Fig {
            value: fmt(total),
            label: "tok every session",
            tone: if total > budget {
                "text-warn"
            } else {
                "text-ink"
            },
        },
        fig(&fmt(budget), "tok budget"),
        Fig {
            value: k1(kb_tok),
            label: "tok of it is knowledge",
            tone: "text-acc",
        },
    ];
    html! {
        (head("context", &format!("The always-on listing uses {:.1}× its token budget", m.budget_ratio()), &lede, &figs))
        div class="px-7 pb-8 max-[600px]:px-4" {
            div class={(CARD) " px-[18px] py-4"} {
                div class="flex gap-0.5 h-[34px] relative mt-[26px] mb-2 font-mono font-medium text-[12.5px]" {
                    div class="flex items-center px-2.5 whitespace-nowrap overflow-hidden bg-accs border border-acc text-white rounded-l-[5px]" style={"width:" (pct(visible)) "%"} {
                        (shown) " shown · " (k1(visible))
                    }
                    @if total > visible {
                        div class="flex items-center justify-end px-2.5 whitespace-nowrap overflow-hidden text-ink2 border border-dashed border-ln rounded-r-[5px] bg-[repeating-linear-gradient(135deg,var(--color-p2)_0_2px,transparent_2px_8px)]" style={"width:" (pct(total - visible)) "%"} {
                            (hidden) " hidden by baby mode · " (k1(total - visible))
                        }
                    }
                    div class="absolute -top-2 -bottom-2 w-0.5 bg-warn" style={"left:" (pct(budget)) "%"} {
                        span class={"absolute bottom-[calc(100%+2px)] text-warn text-xs whitespace-nowrap " (if ratio(budget, scale) > 0.8 { "right-0" } else { "-left-0.5" })} { "budget " (k1(budget)) }
                    }
                }
                div class="flex justify-between font-mono text-xs text-ink3" { span { "0" } span { (fmt(scale)) " tok" } }
            }
            div class="grid grid-cols-2 gap-4 mt-4 max-[820px]:grid-cols-1" {
                div class=(CARD) {
                    h3 class=(SH) { "Where the " (k1(visible)) " visible tokens go" }
                    p class=(SHS) { "One block per description, sized by listing cost, coloured by type. Faded blocks would be dropped if the budget were enforced." }
                    div class="relative h-[380px] mx-3 mb-3 max-[600px]:h-[460px]" {
                        @for (e, q) in items.iter().zip(&rects) {
                            @let mix = if m.dropped.contains(e.name()) { 20 } else { 48 };
                            a href=(sel_href(cx, e.name())) data-sel=(e.name()) title={(e.name()) ": ~" (e.tok) " tok"}
                              class="absolute border border-bg rounded-[3px] px-[7px] py-1.5 overflow-hidden text-ink font-mono text-[11.5px] leading-[1.3] no-underline hover:brightness-125"
                              style={"left:" (n(100.0 * q.x / TM_W)) "%;top:" (n(100.0 * q.y / TM_H)) "%;width:" (n(100.0 * q.w / TM_W)) "%;height:" (n(100.0 * q.h / TM_H)) "%;background:color-mix(in srgb," (e.kind().color()) " " (mix) "%,var(--color-p1))"} {
                                @if q.w > 54.0 && q.h > 24.0 {
                                    span class="block truncate" { (e.name()) }
                                    small class="block truncate text-ink2" { "~" (e.tok) " tok" }
                                }
                            }
                        }
                    }
                    div class="flex flex-wrap gap-x-4 gap-y-2 items-center px-4 pb-3.5 text-[13px] text-ink2" {
                        @for k in Kind::ORDER { span class="inline-flex items-center gap-[7px] whitespace-nowrap" { (glyph(k, 8)) (k.plural()) } }
                    }
                }
                div class=(CARD) {
                    h3 class=(SH) { "Longest bodies (paid only when read)" }
                    p class=(SHS) { (over_rule) " of " (m.all.len()) " break the " (RULE) "-line rule; depth belongs in references/." }
                    div class="px-2 pt-1 pb-2.5" {
                        @for e in &longest { (bar_row(cx, e.name(), 100.0 * ratio(e.lines(), top_lines), &format!("{} ln", fmt(e.lines())), e.lines() > RULE, false)) }
                    }
                }
            }
        }
    }
}

fn sort_value(cx: &Cx<'_>, k: SortKey, a: &Entry, b: &Entry) -> Ordering {
    let area = |e: &Entry| {
        cx.m.areas
            .iter()
            .position(|x| *x == e.s.domain)
            .unwrap_or(usize::MAX)
    };
    let kind = |e: &Entry| {
        Kind::ORDER
            .iter()
            .position(|x| *x == e.kind())
            .unwrap_or(usize::MAX)
    };
    match k {
        SortKey::Name => a.name().cmp(b.name()),
        SortKey::Kind => kind(a).cmp(&kind(b)),
        SortKey::Area => area(a).cmp(&area(b)),
        SortKey::Lines => a.lines().cmp(&b.lines()),
        SortKey::Tokens => a.tok.cmp(&b.tok),
        SortKey::Refs => a.s.references.len().cmp(&b.s.references.len()),
        SortKey::Checks => a.checks.len().cmp(&b.checks.len()),
        SortKey::Links => (a.out.len() + a.inbound.len()).cmp(&(b.out.len() + b.inbound.len())),
        SortKey::Seen => cx.m.heat_of(a.name()).cmp(&cx.m.heat_of(b.name())),
    }
}

const COLS: [(SortKey, &str, bool, bool); 9] = [
    (SortKey::Name, "Entry", false, false),
    (SortKey::Kind, "Type", false, false),
    (SortKey::Area, "Area", false, true),
    (SortKey::Lines, "Body", true, false),
    (SortKey::Tokens, "Listing", true, false),
    (SortKey::Refs, "Refs", true, false),
    (SortKey::Checks, "Checks", true, false),
    (SortKey::Links, "Links", true, true),
    (SortKey::Seen, "Traces", true, true),
];

const TH: &str =
    "font-medium text-ink3 px-2.5 py-[9px] border-b border-ln whitespace-nowrap bg-p1 sticky top-0";
const TD: &str = "px-2.5 py-[7px] border-b border-ln2 align-top";
const TR: &str = "cursor-pointer hover:[&>td]:bg-p2";

fn blank(v: usize) -> String {
    if v == 0 { String::new() } else { v.to_string() }
}

/// The inventory table.
#[must_use]
pub fn inventory(cx: &Cx<'_>) -> Markup {
    let m = cx.m;
    let ui = cx.ui;
    let mut rows: Vec<&Entry> = m.all.iter().collect();
    rows.sort_by(|a, b| {
        let o = sort_value(cx, ui.sort, a, b);
        (if ui.desc { o.reverse() } else { o }).then_with(|| a.name().cmp(b.name()))
    });
    let unset = m.count(Kind::Unset);
    let lede = html! {
        "Type is read only from each SKILL.md " code { "metadata.kind" } " (skill | runbook | gotcha | guide | map | reference)"
        @if unset > 0 { "; " (unset) " of " (m.all.len()) " have none yet and show as Unclassified" }
        ". Area is the library/ folder; always-on entries show as Core."
    };
    let with_refs: Vec<&Entry> = m
        .all
        .iter()
        .filter(|e| !e.s.references.is_empty())
        .collect();
    let body_lines: u64 = m.all.iter().map(Entry::lines).sum();
    html! {
        (head("inventory", &format!("{} entries: {} skills, {} knowledge, {} reference files", m.all.len(), m.count(Kind::Skill), m.knowledge(), m.ref_total()), &lede,
              &[fig(&k1(body_lines), "body lines"), fig(&fmt(m.usage.total), "logged uses")]))
        div class="px-7 pb-8 max-[600px]:px-4" {
            div class={(CARD) " overflow-x-auto"} {
                table class="w-full border-collapse text-[13px]" {
                    thead { tr {
                        @for (k, label, right, hide) in COLS {
                            @let on = ui.sort == k;
                            @let next = ui.with(|u| { if on { u.desc = !u.desc; } else { u.sort = k; u.desc = !k.ascending_first(); } });
                            th class={(TH) (if right { " text-right" } else { " text-left" }) (if hide { " max-[600px]:hidden" } else { "" }) (if on { " text-ink" } else { "" })}
                              aria-sort=(if on { if ui.desc { "descending" } else { "ascending" } } else { "none" }) {
                                a href=(next.here(cx.base)) class="text-inherit no-underline hover:text-ink" { (label) @if on { (if ui.desc { " ↓" } else { " ↑" }) } }
                            }
                        }
                    } }
                    tbody {
                        @for e in &rows {
                            @let seen = m.heat_of(e.name());
                            tr class=(TR) data-href=(sel_href(cx, e.name())) {
                                td class={(TD) " font-mono whitespace-nowrap"} { a href=(sel_href(cx, e.name())) data-sel=(e.name()) class="inline-flex items-center gap-1.5 text-inherit no-underline" { (glyph(e.kind(), 8)) (e.name()) } }
                                td class=(TD) { (kind_tag(e.kind())) }
                                td class={(TD) " max-[600px]:hidden"} { (e.s.domain) }
                                td class={(TD) " text-right font-mono " (if e.lines() > RULE { "text-warn" } else { "" })} { (fmt(e.lines())) }
                                td class={(TD) " text-right font-mono"} { "~" (e.tok) }
                                td class={(TD) " text-right font-mono"} { (blank(e.s.references.len())) }
                                td class={(TD) " text-right font-mono text-warn"} title=(e.checks.join("\n")) { (blank(e.checks.len())) }
                                td class={(TD) " text-right font-mono max-[600px]:hidden"} { (blank(e.out.len() + e.inbound.len())) }
                                td class={(TD) " text-right font-mono max-[600px]:hidden"} { (if seen == 0 { String::new() } else { seen.to_string() }) }
                            }
                        }
                    }
                }
            }
            h2 class="text-base font-semibold mt-7 mb-2.5" { "Knowledge files: references/" }
            p class="text-ink2 -mt-1 mb-3 text-[13.5px]" { (m.ref_total()) " files across " (with_refs.len()) " entries, loaded only when a step asks for them." }
            div class={(CARD) " overflow-x-auto"} {
                table class="w-full border-collapse text-[13px]" {
                    thead { tr { th class={(TH) " text-left"} { "File" } th class={(TH) " text-left"} { "Belongs to" } th class={(TH) " text-left max-[600px]:hidden"} { "Type" } } }
                    tbody {
                        @for e in &with_refs {
                            @for f in &e.s.references {
                                tr class=(TR) data-href=(sel_href(cx, e.name())) {
                                    td class={(TD) " font-mono"} { "references/" (f) }
                                    td class={(TD) " font-mono"} { a href=(sel_href(cx, e.name())) data-sel=(e.name()) class="text-inherit no-underline" { (e.name()) } }
                                    td class={(TD) " max-[600px]:hidden"} { (kind_tag(e.kind())) }
                                }
                            }
                        }
                    }
                }
            }
            div class="border border-dashed border-ln rounded-lg px-4 py-3.5 mt-4 text-ink2 text-[13.5px]" {
                h3 class="m-0 mb-1.5 text-[13.5px] text-ink" { "Not shown here" }
                ul class="mt-1.5 mb-0 pl-[18px] list-disc" {
                    @if m.baby { li { (m.total - m.all.len()) " entries hidden by baby mode (" (k1(m.context.total_tokens_est.get().saturating_sub(m.visible_tokens()))) " tok of listing); press B" } }
                    li { "knowledge kept outside skill folders, and the contents and sizes of reference files" }
                    li { "usage hook: " (fmt(m.usage.total)) " events so far. Traces: transcripts from one machine only (CC_PROJECTS)" }
                    li { "created/updated dates: " (m.all.iter().filter(|e| e.s.updated.is_some()).count()) " of " (m.all.len()) " entries have one" }
                }
            }
        }
    }
}
