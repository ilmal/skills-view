//! The workspace frame: title bar with tabs, explorer, editor, inspector,
//! status bar. Regions carry ids so the client can swap them in place.

use maud::{DOCTYPE, Markup, html};

use super::Cx;
use super::model::{Entry, ROOT, RULE, fmt, k1};
use super::parts::{
    CHIP, FAVICON, KVS, NOTE, SEC, entry_chip, glyph, kind_tag, logo, sel_href, tab,
};
use super::rich;
use super::ui::View;
use crate::api::Kind;

/// The whole page around an editor body.
#[must_use]
pub fn page(cx: &Cx<'_>, title: &str, editor: &Markup) -> Markup {
    let map = cx.ui.view == View::Map;
    let grid = if map {
        "grid grid-cols-[minmax(0,1fr)]"
    } else {
        "grid grid-cols-[270px_minmax(0,1fr)_390px] max-[1180px]:grid-cols-[270px_minmax(0,1fr)] max-[820px]:grid-cols-[minmax(0,1fr)]"
    };
    html! {
        (DOCTYPE)
        html lang="en" class="h-full" {
            head {
                meta charset="utf-8";
                meta name="viewport" content="width=device-width,initial-scale=1,viewport-fit=cover";
                title { (title) " · skills-view" }
                link rel="icon" type="image/svg+xml" href=(FAVICON);
                link rel="stylesheet" href={(cx.assets) "/app.css"};
                script type="module" src={(cx.assets) "/app.js"} {}
            }
            body class="h-full m-0 bg-bg text-ink font-ui text-[13.5px] leading-normal overflow-hidden antialiased"
                 data-view=(cx.ui.view.slug()) data-base=(cx.base) data-mapmode[map] {
                div class={(grid) " grid-rows-[46px_minmax(0,1fr)_26px] max-[600px]:grid-rows-[auto_minmax(0,1fr)_26px] h-full"} {
                    (topbar(cx))
                    (explorer(cx))
                    main id="ed" class={"overflow-auto bg-bg relative " (if map { "overflow-hidden" } else { "" })} { (editor) }
                    (inspector(cx))
                    (statusbar(cx))
                }
                div id="scrim" class="hidden fixed inset-x-0 top-[46px] bottom-[26px] bg-black/45 z-40 data-open:block max-[600px]:top-[84px]" {}
                div id="tip" role="tooltip" class="hidden fixed z-[80] pointer-events-none bg-p3 border border-ln text-ink rounded-md px-2.5 py-[7px] text-[13px] max-w-80 shadow-[0_8px_24px_rgba(0,0,0,.4)] [&_b]:font-mono [&_b]:font-medium [&_b]:text-[12.5px]" {}
            }
        }
    }
}

/// Tabs served by the browser app: label, sub-label, query.
const APP_TABS: [(&str, &str, &str); 3] = [
    ("Deep dive", "context, time", ""),
    ("Patterns", "across sessions", "?view=patterns"),
    ("Findings", "from agents", "?view=findings"),
];

fn topbar(cx: &Cx<'_>) -> Markup {
    let toggle = if cx.ui.baby { "off" } else { "on" };
    html! {
        div class="col-span-full flex items-stretch bg-p1 border-b border-ln max-[600px]:flex-wrap" {
            a href={(cx.base) "/"} class="flex items-center gap-2 px-4 w-[270px] flex-none border-r border-ln text-[13px] text-ink2 no-underline whitespace-nowrap max-[820px]:w-auto max-[820px]:border-r-0 max-[600px]:flex-1 max-[600px]:min-h-[42px]" {
                (logo(22)) span { b class="text-ink font-semibold" { "skills" } "-view" }
                @if !cx.m.live { span class="bg-acc text-white rounded-full px-2 py-px text-[11px] font-semibold" { "demo" } }
            }
            nav id="tabs" aria-label="Views" class="flex flex-1 overflow-x-auto [scrollbar-width:none] max-[600px]:order-3 max-[600px]:basis-full max-[600px]:border-t max-[600px]:border-ln2" {
                @for v in View::ALL {
                    @let (name, sub) = tab(v);
                    @let on = v == cx.ui.view;
                    a href=(cx.ui.with(|u| u.step = None).href(cx.base, v)) aria-current=(if on { "page" } else { "false" })
                      class={"relative flex items-center gap-2 px-[18px] no-underline border-r border-ln2 text-[13.5px] font-medium whitespace-nowrap hover:text-ink hover:bg-p2 max-[600px]:px-3 max-[600px]:min-h-10 "
                             (if on { "text-ink bg-bg before:absolute before:inset-x-0 before:top-0 before:h-0.5 before:bg-acc" } else { "text-ink3" })} {
                        (name) span class="font-mono text-xs text-ink3 max-[1560px]:hidden" { (sub) }
                    }
                }
                // The analysis views live in the browser app at /app/, same
                // tab strip, so the two read as one workspace.
                @if cx.m.live {
                    @for (name, sub, q) in APP_TABS {
                        a href={(cx.base) "/app/" (q)} aria-current="false"
                          class="relative flex items-center gap-2 px-[18px] no-underline border-r border-ln2 text-[13.5px] font-medium whitespace-nowrap text-ink3 hover:text-ink hover:bg-p2 max-[600px]:px-3 max-[600px]:min-h-10" {
                            (name) span class="font-mono text-xs text-ink3 max-[1560px]:hidden" { (sub) }
                        }
                    }
                }
            }
            @if cx.ui.view != View::Map {
                button type="button" data-panel="ex" class="hidden max-[820px]:block border-0 border-l border-ln bg-transparent text-ink2 px-3.5 cursor-pointer text-[13.5px] font-medium hover:text-ink hover:bg-p2" { "Files" }
            }
            a href={(cx.base) "/baby?to=" (toggle) "&back=" (super::ui::encode(&cx.ui.here(cx.base)))} id="baby" data-full
              title="Showcase filter (B). Convenience, not security."
              class={"flex items-center flex-none border-l border-ln px-3.5 no-underline text-[12.5px] font-medium whitespace-nowrap hover:bg-p2 hover:text-ink "
                     (if cx.ui.baby { "text-k-gotcha" } else { "text-ink2" })} {
                "Baby mode: " (if cx.ui.baby { "on" } else { "off" })
            }
        }
    }
}

fn drawer(cx: &Cx<'_>, left: bool) -> &'static str {
    match (cx.ui.view == View::Map, left) {
        (true, true) => {
            "fixed top-[46px] bottom-[26px] left-0 w-[min(300px,88%)] z-50 -translate-x-[102%] data-open:translate-x-0 transition-transform duration-200 shadow-[0_0_34px_rgba(0,0,0,.5)] max-[600px]:top-[84px]"
        }
        (true, false) => {
            "fixed top-[46px] bottom-[26px] right-0 w-[min(420px,100%)] z-50 translate-x-[102%] data-open:translate-x-0 transition-transform duration-200 shadow-[0_0_34px_rgba(0,0,0,.5)] max-[600px]:top-[84px]"
        }
        (false, true) => {
            "max-[820px]:fixed max-[820px]:top-[46px] max-[820px]:bottom-[26px] max-[820px]:left-0 max-[820px]:w-[min(300px,88%)] max-[820px]:z-50 max-[820px]:-translate-x-[102%] max-[820px]:data-open:translate-x-0 transition-transform duration-200 max-[820px]:shadow-[12px_0_30px_rgba(0,0,0,.45)] max-[600px]:top-[84px]"
        }
        (false, false) => {
            "max-[1180px]:fixed max-[1180px]:top-[46px] max-[1180px]:bottom-[26px] max-[1180px]:right-0 max-[1180px]:w-[min(420px,100%)] max-[1180px]:z-50 max-[1180px]:translate-x-[102%] max-[1180px]:data-open:translate-x-0 transition-transform duration-200 max-[1180px]:shadow-[-12px_0_30px_rgba(0,0,0,.45)] max-[600px]:top-[84px]"
        }
    }
}

fn explorer(cx: &Cx<'_>) -> Markup {
    let q = cx.ui.exq.trim().to_lowercase();
    let hit = |e: &&Entry| q.is_empty() || e.matches(&q);
    let skills: Vec<&Entry> = cx.m.of_kind(Kind::Skill).filter(hit).collect();
    let kb: Vec<(Kind, Vec<&Entry>)> = Kind::ORDER
        .into_iter()
        .skip(1)
        .map(|k| (k, cx.m.of_kind(k).filter(hit).collect()))
        .collect();
    let kbn: usize = kb.iter().map(|(_, l)| l.len()).sum();
    let unset = cx.m.count(Kind::Unset);
    let (kb_glyph, kb_label) = if unset == cx.m.all.len() {
        (Kind::Unset, "Not yet classified")
    } else if unset > 0 {
        (Kind::Map, "Knowledge and unclassified")
    } else {
        (Kind::Map, "Knowledge, for the agent")
    };
    let open = |_: &str| true;
    html! {
        aside id="ex" aria-label="Explorer" class={"bg-p1 border-r border-ln flex flex-col overflow-hidden " (drawer(cx, true))} {
            div class="text-xs font-semibold text-ink3 px-3.5 pt-3 pb-2 flex items-center gap-1.5" {
                "Explorer" b class="ml-auto font-mono font-normal text-xs text-ink3" { (skills.len() + kbn) "/" (cx.m.all.len()) }
                button type="button" data-close class="hidden data-show:inline-block border border-ln bg-p2 rounded-md min-h-8 px-2 text-[13px] text-ink2 cursor-pointer" data-show[cx.ui.view == View::Map] { "Close" }
            }
            form method="get" action=(cx.ui.here(cx.base)) data-live="exq" class="mx-2.5 mb-2" role="search" {
                @for (k, v) in cx.ui.pairs() { @if k != "exq" { input type="hidden" name=(k) value=(v); } }
                input id="exq" name="exq" type="search" value=(cx.ui.exq) placeholder="Filter skills and files" autocomplete="off" aria-label="Filter skills and files"
                  class="w-full text-sm text-ink bg-bg border border-ln rounded-md px-2.5 py-[7px] min-h-9 focus:outline-none focus:border-acc";
            }
            div class="overflow-auto flex-1 px-1.5 pb-4 font-mono text-[13px] leading-[1.2]" {
                details open[open("skills")] class="group/s" {
                    summary class=(SUMMARY_TOP) { span class=(TWIST) { "›" } (glyph(Kind::Skill, 8)) span class="truncate flex-1" { "Skills, tasks to run" } span class="text-[11.5px] text-ink3" { (skills.len()) } }
                    @for e in &skills { (ex_entry(cx, e, "pl-4", "pl-8", !q.is_empty())) }
                }
                details open[open("kb")] {
                    summary class=(SUMMARY_TOP) { span class=(TWIST) { "›" } (glyph(kb_glyph, 8)) span class="truncate flex-1" { (kb_label) } span class="text-[11.5px] text-ink3" { (kbn) } }
                    @for (k, list) in &kb {
                        @if !list.is_empty() {
                            details open class="pl-4" {
                                summary class={(TR) " font-sans font-medium text-[13px] text-ink"} { span class=(TWIST) { "›" } span class="truncate flex-1" { (k.plural()) } span class="text-[11.5px] text-ink3" { (list.len()) } }
                                @for e in list { (ex_entry(cx, e, "pl-8", "pl-12", !q.is_empty())) }
                            }
                        }
                    }
                }
                @if skills.len() + kbn == 0 { div class={(TR) " text-ink3"} { "no match" } }
            }
        }
    }
}

const TR: &str = "flex items-center gap-1.5 px-2 py-1 rounded-[5px] text-ink2 whitespace-nowrap min-h-7 w-full cursor-pointer list-none [&::-webkit-details-marker]:hidden hover:bg-p2 hover:text-ink";
const SUMMARY_TOP: &str = "flex items-center gap-1.5 px-2 py-1 rounded-[5px] whitespace-nowrap min-h-7 w-full cursor-pointer list-none [&::-webkit-details-marker]:hidden hover:bg-p2 font-sans font-semibold text-[13px] text-ink";
const TWIST: &str = "w-2.5 flex-none text-ink3 inline-block transition-transform [details[open]>summary>&]:rotate-90";

fn ex_entry(cx: &Cx<'_>, e: &Entry, pad: &str, pad2: &str, open: bool) -> Markup {
    let on = cx.ui.sel.as_ref() == Some(e.name());
    let lines = e.lines();
    html! {
        details class=(pad) open[open || on] {
            summary class={(TR) " " (if on { "bg-accs text-white shadow-[inset_0_0_0_1px_var(--color-acc)]" } else { "" })} {
                span class=(TWIST) { "›" }
                (glyph(e.kind(), 8))
                a href=(if on { cx.ui.with(|u| u.sel = None).here(cx.base) } else { sel_href(cx, e.name()) }) data-sel=(e.name())
                  class="truncate flex-1 text-inherit no-underline" { (e.name()) }
                span class={"text-[11.5px] " (if lines > RULE { "text-warn" } else { "text-ink3" })} { (k1(lines)) }
            }
            div class={(pad2) " flex items-center gap-1.5 px-2 py-1 min-h-7 text-ink2"} { "SKILL.md" span class="ml-auto text-[11.5px] text-ink3" { "~" (e.tok) " tok" } }
            @for f in &e.s.references { div class={(pad2) " flex items-center px-2 py-1 min-h-7 text-ink3"} { "references/" (f) } }
        }
    }
}

fn role(e: &Entry) -> Markup {
    match e.kind() {
        Kind::Unset => {
            html! { "No " code { "kind:" } " in its frontmatter yet, so this view does not say whether Claude runs it or consults it." }
        }
        Kind::Skill => html! { "Run it: Claude executes this as a task when asked." },
        Kind::Runbook => {
            html! { "Consult it: knowledge the agent reads to diagnose a matching ticket." }
        }
        Kind::Gotcha => {
            html! { "Consult it: knowledge the agent reads before acting, to avoid known traps." }
        }
        _ => {
            html! { "Consult it: knowledge the agent reads to understand how the system is wired." }
        }
    }
}

fn inspector(cx: &Cx<'_>) -> Markup {
    let e = cx.ui.sel.as_ref().and_then(|n| cx.m.get(n));
    let title = match e.map(Entry::kind) {
        None => "Overview",
        Some(Kind::Skill) => "Skill",
        Some(Kind::Unset) => "Unclassified",
        Some(_) => "Knowledge",
    };
    let open = e.is_some() && cx.ui.view == View::Map;
    html! {
        aside id="ins" aria-label="Inspector" data-open[open]
          class={"bg-p1 border-l border-ln overflow-auto flex flex-col " (drawer(cx, false))} {
            div class="flex items-center gap-1.5 py-2 pr-2.5 pl-4 border-b border-ln2 sticky top-0 bg-p1 z-[2]" {
                span class="flex-1 text-xs font-semibold text-ink3" { (title) }
                button type="button" data-close class="border border-ln bg-p2 rounded-md min-h-8 px-2 text-[13px] text-ink2 cursor-pointer hover:text-ink" { "Close" }
            }
            div class="px-4 pt-4 pb-7" {
                @match e { Some(e) => (entry_panel(cx, e)), None => (overview(cx)) }
            }
        }
    }
}

fn overview(cx: &Cx<'_>) -> Markup {
    let m = cx.m;
    html! {
        h2 class="font-mono font-semibold text-[17px] leading-[1.3] mt-1.5 mb-2.5" { (ROOT) }
        p class="text-ink2 text-[13.5px] mt-0 mb-2.5" { "Two kinds of entries live here, and the agent should treat them differently:" }
        @for k in Kind::ORDER {
            div class="flex gap-2.5 items-start my-2" {
                span class="mt-[5px]" { (glyph(k, 10)) }
                div { b class="block text-[13px] font-semibold text-ink" { (k.plural()) " · " (m.count(k)) } span class="text-[12.5px] text-ink2" { (k.blurb()) } }
            }
        }
        dl class={(KVS) " mt-2.5"} {
            dt { "Shown" } dd { (m.all.len()) " of " (m.total) }
            dt { "Reference files" } dd { (m.ref_total()) }
            dt { "Cross-links" } dd { (m.link_total()) }
            dt { "Listing cost" } dd class=(if m.budget_ratio() > 1.0 { "text-warn" } else { "" }) { (fmt(m.context.total_tokens_est.get())) " / " (fmt(m.context.budget_tokens.get())) " tok" }
            dt { "Traces" } dd { (m.traces.len()) " sessions" }
            dt { "Baby mode" } dd { (if m.baby { "on, press B" } else { "off, press B" }) }
            dt { "Generated" } dd { (super::model::stamp(Some(m.meta.generated_at.as_str()), 16)) " UTC" }
        }
    }
}

fn entry_panel(cx: &Cx<'_>, e: &Entry) -> Markup {
    let both: Vec<_> = e.out.iter().filter(|n| e.inbound.contains(n)).collect();
    let in_traces: Vec<_> =
        cx.m.traces
            .iter()
            .filter(|t| t.events.iter().any(|ev| ev.node() == e.name()))
            .collect();
    let lines = e.lines();
    let body =
        e.s.description
            .split("⚠️")
            .next()
            .unwrap_or_default()
            .trim();
    html! {
        div class="flex flex-wrap gap-1.5 items-center text-[12.5px] text-ink2" {
            (kind_tag(e.kind())) span { (e.s.domain) } span class="text-ink3" { (if e.kind() == Kind::Unset { "no kind: yet" } else { "frontmatter" }) }
        }
        h2 class="font-mono font-semibold text-[17px] leading-[1.3] mt-1.5 mb-2.5 [overflow-wrap:anywhere]" { (e.name()) }
        p class="mt-0 mb-1.5 text-[13px] text-ink2 border-l-2 border-ln pl-2.5 [&_code]:font-mono" { (role(e)) }
        @if !e.checks.is_empty() {
            div class=(SEC) { "Checks (" (e.checks.len()) ")" }
            ul class="m-0 pl-[18px] text-[13px] text-ink2 marker:text-warn" { @for c in &e.checks { li class="my-[3px]" { (c) } } }
        }
        @if !e.triggers.is_empty() {
            div class=(SEC) { (if e.kind() == Kind::Skill { "Invoke with" } else { "Quoted phrases that lead here" }) }
            div class="flex flex-wrap gap-1.5" { @for t in e.triggers.iter().take(8) { span class="border border-ln rounded-full px-2.5 py-[3px] text-[12.5px] text-[#ce9178]" { (t) } } }
        }
        div class=(SEC) { "Description (in the listing)" }
        p class="mt-0 mb-2.5 text-[13.5px] leading-[1.6] text-ink" { (rich::inline(cx, body)) }
        dl class=(KVS) {
            dt { "Path" } dd { (e.s.path) }
            dt { "Body" } dd class=(if lines > RULE { "text-warn" } else { "" }) {
                (fmt(lines)) " lines" @if lines > RULE { " (" (format!("{:.1}", super::model::ratio(lines, RULE))) "× rule)" }
            }
            dt { "Listing" } dd { "~" (e.tok) " tok" (if cx.m.dropped.contains(e.name()) { ", dropped first" } else { ", kept" }) }
            dt { "Tier" } dd { (if e.s.tier == crate::api::Tier::AlwaysOn { "always-on" } else { "library" }) }
            dt { "Uses" } dd { (fmt(e.s.usage.total.get())) }
        }
        div class=(SEC) { "references/ (" (e.s.references.len()) ")" }
        @if e.s.references.is_empty() { p class=(NOTE) { "none" } } @else {
            ul class="mt-1 mb-0 p-0 list-none font-mono text-[12.5px] text-ink2" { @for f in &e.s.references { li class="py-0.5 before:content-['└_'] before:text-ink3" { (f) } } }
        }
        div class=(SEC) { "Links" }
        @if e.out.is_empty() && e.inbound.is_empty() { p class=(NOTE) { "none among entries shown" } } @else {
            div class="flex flex-wrap gap-1.5" {
                @for n in &e.out { (entry_chip(cx, n, if both.contains(&n) { "both ways" } else { "links to" })) }
                @for n in e.inbound.iter().filter(|n| !both.contains(n)) { (entry_chip(cx, n, "links here")) }
            }
        }
        div class=(SEC) { "In traces (" (in_traces.len()) ")" }
        @if in_traces.is_empty() { p class=(NOTE) { "not visited in any session yet" } } @else {
            div class="flex flex-wrap gap-1.5" {
                @for t in in_traces {
                    a class=(CHIP) href=(cx.ui.with(|u| { u.trace = Some(t.id.clone()); u.step = None; }).href(cx.base, View::Traces)) {
                        (t.task.chars().take(44).collect::<String>()) @if t.task.chars().count() > 44 { "…" }
                    }
                }
            }
        }
    }
}

fn statusbar(cx: &Cx<'_>) -> Markup {
    let m = cx.m;
    let ts = m.meta.generated_at.as_str();
    let date = ts.get(..10).unwrap_or_default();
    let hm = ts.get(11..16).unwrap_or_default();
    html! {
        footer id="sb" class="col-span-full flex gap-[18px] items-center bg-p1 pr-3.5 border-t border-ln font-mono text-xs text-ink3 whitespace-nowrap overflow-hidden [&>span]:flex-none" {
            span class="bg-acc text-white self-stretch flex items-center px-3" {
                (if m.live { "live".to_owned() } else { format!("snapshot {date}") }) " · " (hm) "Z" @if m.baby { " · baby mode" }
            }
            span { "■ " (m.count(Kind::Skill)) " skills" }
            span { "● " (m.knowledge()) " knowledge" }
            span class="max-[600px]:hidden" { (m.ref_total()) " refs" }
            span { "◌ " (m.count(Kind::Unset)) " unclassified" }
            span class=(if m.budget_ratio() > 1.0 { "text-warn" } else { "" }) { "listing " (fmt(m.context.total_tokens_est.get())) "/" (fmt(m.context.budget_tokens.get())) " tok" }
            span class="max-[600px]:hidden" { (m.traces.len()) " traces" }
        }
    }
}
