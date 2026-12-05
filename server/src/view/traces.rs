//! Traces: real sessions, replayed step by step on the tree, with the
//! gateway's real context growth and an estimated composition treemap.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use maud::{Markup, html};

use super::Cx;
use super::geom::{n, polyline, squarify};
use super::map::{fu, groups};
use super::model::{Entry, RULE, dtf, fmt, k1, num, stamp, whole};
use super::parts::{CARD, NOTE, SH, SHS, bar_row, entry_chip, fig, glyph, head, icon};
use crate::api::{CallKind, LedgerCall, LedgerTurn, Trace, TraceDetail, TraceEvent};
use crate::types::{IsoTimestamp, SkillName};

/// Where a call's fetched content is bucketed for the breakdown. Reads from
/// the skills repo count as skill content — SKILL.md text arrives through
/// `Read` results, so bucketing those under "file reads" hides the single
/// biggest context source.
fn bucket_of(c: &LedgerCall) -> Bucket {
    match c.kind {
        CallKind::Skill => Bucket::Skills,
        CallKind::Read | CallKind::Search => {
            if c.target.contains("/.claude/skills/") {
                Bucket::Skills
            } else if c.kind == CallKind::Read {
                Bucket::Reads
            } else {
                Bucket::Search
            }
        }
        CallKind::Bash => Bucket::Bash,
        CallKind::Task => Bucket::Tasks,
        CallKind::Web => Bucket::Web,
        CallKind::Edit | CallKind::Plan | CallKind::Ask | CallKind::Other => Bucket::Other,
    }
}

/// Breakdown buckets, in display order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Bucket {
    Skills,
    Reads,
    Search,
    Bash,
    Tasks,
    Web,
    Other,
}

impl Bucket {
    const ALL: [Self; 7] = [
        Self::Skills,
        Self::Reads,
        Self::Search,
        Self::Bash,
        Self::Tasks,
        Self::Web,
        Self::Other,
    ];

    const fn label(self) -> &'static str {
        match self {
            Self::Skills => "Skill system files",
            Self::Reads => "File reads",
            Self::Search => "Search results",
            Self::Bash => "Bash output",
            Self::Tasks => "Subagent results",
            Self::Web => "Web fetches",
            Self::Other => "Edits & other",
        }
    }

    const fn color(self) -> &'static str {
        match self {
            Self::Skills => "var(--color-k-skill)",
            Self::Reads => "var(--color-acc2)",
            Self::Search => "var(--color-k-reference)",
            Self::Bash => "var(--color-k-gotcha)",
            Self::Tasks => "var(--color-k-map)",
            Self::Web => "var(--color-k-guide)",
            Self::Other => "var(--color-k-unset)",
        }
    }

    fn matches(self, f: super::ui::CallFilter) -> bool {
        match f {
            super::ui::CallFilter::All => true,
            super::ui::CallFilter::Skills => self == Self::Skills,
            super::ui::CallFilter::Reads => self == Self::Reads,
            super::ui::CallFilter::Search => self == Self::Search,
            super::ui::CallFilter::Subagents => self == Self::Tasks,
            super::ui::CallFilter::Web => self == Self::Web,
            super::ui::CallFilter::Bash => self == Self::Bash,
            super::ui::CallFilter::Other => self == Self::Other,
        }
    }
}

/// What a replay has reached by its current step.
#[derive(Default)]
struct Reached {
    all: BTreeSet<SkillName>,
    files: BTreeSet<String>,
    order: HashMap<String, usize>,
}

fn reached(t: &Trace, upto: usize) -> Reached {
    let mut h = Reached::default();
    let mut k = 0;
    for e in t.events.iter().take(upto + 1) {
        let node = e.node();
        h.all.insert(node.clone());
        let key = match e {
            TraceEvent::Ref { file, .. } => {
                let key = format!("{node}/{file}");
                h.files.insert(key.clone());
                key
            }
            _ => node.to_string(),
        };
        h.order.entry(key).or_insert_with(|| {
            k += 1;
            k
        });
    }
    h
}

fn badge(x: f64, y: f64, k: usize) -> Markup {
    html! {
        g {
            circle cx=(n(x)) cy=(n(y)) r="8" fill="var(--color-acc)" {}
            text x=(n(x)) y=(n(y + 3.5)) text-anchor="middle" class="badge" { (k) }
        }
    }
}

const TREE_W: f64 = 700.0;

/// The trace's path drawn on the tree: only the entries it reached.
fn path_tree(cx: &Cx<'_>, h: &Reached) -> Markup {
    if h.all.is_empty() {
        return html! { p class="p-5 text-ink3 m-0" { "Nothing to draw yet." } };
    }
    let list: Vec<&Entry> =
        cx.m.all
            .iter()
            .filter(|e| h.all.contains(e.name()))
            .collect();
    let gs = groups(cx, &list);
    let (row_h, top) = (26.0, 34.0);
    let (xr, xa, xs, xf) = (16.0, 150.0, 300.0, TREE_W - 230.0);
    // (entry, file) rows; None entry = spacer between groups.
    let mut rows: Vec<Option<(&Entry, Option<String>)>> = Vec::new();
    let mut sy: HashMap<&SkillName, f64> = HashMap::new();
    for (gi, g) in gs.iter().enumerate() {
        if gi > 0 {
            rows.push(None);
        }
        for e in &g.items {
            let files: Vec<String> =
                e.s.references
                    .iter()
                    .map(ToString::to_string)
                    .filter(|f| h.files.contains(&format!("{}/{f}", e.name())))
                    .collect();
            let start = rows.len();
            if files.is_empty() {
                rows.push(Some((e, None)));
            } else {
                rows.extend(files.into_iter().map(|f| Some((*e, Some(f)))));
            }
            sy.insert(
                e.name(),
                top + (fu(start + rows.len() - 1) / 2.0) * row_h + row_h / 2.0,
            );
        }
    }
    let ry_of = |i: usize| top + fu(i) * row_h + row_h / 2.0;
    let gy: Vec<f64> = gs
        .iter()
        .map(|g| {
            let ys: Vec<f64> = g
                .items
                .iter()
                .filter_map(|e| sy.get(e.name()).copied())
                .collect();
            f64::midpoint(
                ys.iter().copied().fold(f64::MAX, f64::min),
                ys.iter().copied().fold(f64::MIN, f64::max),
            )
        })
        .collect();
    let ry = if gy.is_empty() {
        top
    } else {
        f64::midpoint(
            gy.iter().copied().fold(f64::MAX, f64::min),
            gy.iter().copied().fold(f64::MIN, f64::max),
        )
    };
    let height = top + fu(rows.len()) * row_h + 24.0;
    let cv = |x1: f64, y1: f64, x2: f64, y2: f64| {
        let m = f64::midpoint(x1, x2);
        format!(
            "M{},{} C{},{} {},{} {},{}",
            n(x1),
            n(y1),
            n(m),
            n(y1),
            n(m),
            n(y2),
            n(x2),
            n(y2)
        )
    };
    let lw = |e: &Entry| fu(e.name().as_str().chars().count()) * 7.6 + 84.0;
    html! {
        svg width=(n(TREE_W)) height=(n(height)) role="img" aria-label="Path through the tree" class="tree block" {
            @for (g, y) in gs.iter().zip(&gy) {
                path d=(cv(xr, ry, xa, *y)) fill="none" stroke="var(--color-ln)" stroke-width="1.5" {}
                @for e in &g.items {
                    @if let Some(ey) = sy.get(e.name()) { path d=(cv(xa, *y, xs, *ey)) fill="none" stroke="var(--color-acc2)" stroke-width="2" {} }
                }
            }
            @for (i, r) in rows.iter().enumerate() {
                @if let Some((e, Some(f))) = r {
                    @let y = ry_of(i);
                    @let key = format!("{}/{f}", e.name());
                    @let x1 = f64::min(xs + lw(e), xf - 40.0);
                    path d=(cv(x1, sy.get(e.name()).copied().unwrap_or(y), xf - 8.0, y)) fill="none" stroke="var(--color-acc2)" stroke-width="2" {}
                    g {
                        circle cx=(n(xf - 4.0)) cy=(n(y)) r="3" fill="var(--color-acc2)" {}
                        text x=(n(xf + 4.0)) y=(n(y + 4.0)) class="sm" style="fill:var(--color-acc2)" { "references/" (f) }
                        @if let Some(k) = h.order.get(&key) { (badge(xf + 14.0 + fu(f.chars().count() + 11) * 6.7, y, *k)) }
                    }
                }
            }
            circle cx=(n(xr)) cy=(n(ry)) r="6" fill="var(--color-ink2)" {}
            text x=(n(xr - 4.0)) y="16" class="ar" { (super::model::ROOT) }
            path d={"M" (n(xr)) ",22 L" (n(xr)) "," (n(ry - 7.0))} stroke="var(--color-ln)" stroke-dasharray="2 3" {}
            @for (g, y) in gs.iter().zip(&gy) {
                g {
                    circle cx=(n(xa)) cy=(n(*y)) r="6" fill=(g.color) stroke="var(--color-bg)" stroke-width="2" {}
                    text x=(n(xa)) y=(n(*y - 13.0)) text-anchor="middle" class="ar" { (g.label) " " (g.items.len()) }
                }
            }
            @for e in &list {
                @if let Some(&y) = sy.get(e.name()) {
                    @let r = 4.0 + num(e.lines()).sqrt() / 10.0;
                    @let over = e.lines() > RULE;
                    a href=(super::parts::sel_href(cx, e.name())) class="nd" data-sel=(e.name()) data-tip=(super::map::tip(cx, e)) {
                        @if e.kind() == crate::api::Kind::Skill {
                            rect x=(n(xs - r)) y=(n(y - r)) width=(n(2.0 * r)) height=(n(2.0 * r)) rx="2" fill=(e.kind().color()) stroke=(if over { "var(--color-warn)" } else { "var(--color-acc2)" }) stroke-width="2" {}
                        } @else {
                            circle cx=(n(xs)) cy=(n(y)) r=(n(r)) fill=(e.kind().color()) stroke=(if over { "var(--color-warn)" } else { "var(--color-acc2)" }) stroke-width="2" {}
                        }
                        text x=(n(xs + 14.0)) y=(n(y + 4.0)) style="fill:#fff" { (e.name()) }
                        text x=(n(xs + 14.0 + fu(e.name().as_str().chars().count()) * 7.6 + 8.0)) y=(n(y + 4.0)) class="sm" {
                            tspan style=(if over { "fill:var(--color-warn)" } else { "" }) { (k1(e.lines())) " ln" }
                        }
                        @if let Some(k) = h.order.get(e.name().as_str()) { (badge(xs - 22.0, y, *k)) }
                    }
                }
            }
        }
    }
}

fn event_label(e: &TraceEvent) -> (&'static str, &'static str) {
    match e {
        TraceEvent::Invoke { .. } => ("Invoked (Skill tool)", "text-ink"),
        TraceEvent::Read { .. } => ("Read", "text-ink"),
        TraceEvent::Ref { .. } => ("Read reference", "text-acc2"),
    }
}

const fn dt_of(e: &TraceEvent) -> u64 {
    match e {
        TraceEvent::Invoke { dt, .. }
        | TraceEvent::Read { dt, .. }
        | TraceEvent::Ref { dt, .. } => dt.get(),
    }
}

const IB: &str = "inline-flex items-center justify-center border border-ln bg-p2 rounded-md min-w-[34px] min-h-8 cursor-pointer text-ink2 text-[13px] px-2 no-underline hover:text-ink hover:border-ink3";

fn replay(cx: &Cx<'_>, t: &Trace, step: usize) -> Markup {
    let last = t.events.len().saturating_sub(1);
    let at = |s: usize| {
        cx.ui
            .with(|u| {
                u.trace = Some(t.id.clone());
                u.step = Some(s);
            })
            .here(cx.base)
    };
    let dt = t.events.get(step).map_or(0, dt_of);
    let h = reached(t, step);
    html! {
        div class={(CARD) " overflow-hidden"} id="replay" data-step=(step) data-last=(last) data-step-url=(at(0)) {
            div class="flex flex-wrap items-center gap-x-3.5 gap-y-2.5 px-3 py-2.5 border-b border-ln bg-p2" {
                div class="flex gap-1" {
                    a class=(IB) href=(at(0)) aria-label="First step" { (icon("first")) }
                    a class=(IB) href=(at(step.saturating_sub(1))) aria-label="Previous step" data-key="ArrowLeft" { (icon("prev")) }
                    button type="button" class={(IB) " min-w-16 !bg-acc !border-acc !text-white"} data-play { "Play" }
                    a class=(IB) href=(at((step + 1).min(last))) aria-label="Next step" data-key="ArrowRight" { (icon("next")) }
                    a class=(IB) href=(at(last)) aria-label="Last step" { (icon("last")) }
                }
                input type="range" id="scrub" min="0" max=(last) value=(step) aria-label="Step" class="flex-1 min-w-[140px] accent-acc";
                span class="font-mono text-[12.5px] text-ink2 whitespace-nowrap" { "step " (step + 1) "/" (last + 1) " · " (dtf(dt)) }
            }
            div class="flex flex-wrap gap-x-[18px] gap-y-1.5 px-3 py-2 text-[12.5px] text-ink2 border-b border-ln2" {
                span class="inline-flex items-center gap-1.5" { (glyph(crate::api::Kind::Runbook, 10)) "read or invoked" }
                span class="inline-flex items-center gap-1.5" { i class="not-italic w-4 h-4 rounded-full bg-acc text-white text-[10px] leading-4 font-semibold text-center" { "1" } "order entered" }
            }
            div class="overflow-x-auto border-b border-ln bg-bg" { (path_tree(cx, &h)) }
            ol class="list-none m-0 py-2 max-h-[520px] overflow-auto max-[1180px]:max-h-[340px]" id="timeline" {
                @for (i, e) in t.events.iter().enumerate() {
                    @let (label, tone) = event_label(e);
                    @let state = match i.cmp(&step) { std::cmp::Ordering::Equal => "bg-accs border-l-acc", std::cmp::Ordering::Greater => "opacity-40 border-l-transparent", std::cmp::Ordering::Less => "border-l-transparent" };
                    li class={"grid grid-cols-[46px_minmax(0,1fr)] gap-x-2.5 gap-y-0.5 py-[7px] pr-3.5 pl-3 border-l-[3px] text-[13px] hover:bg-p2 " (state)} data-cur[i == step] {
                        a href=(at(i)) class="row-span-2 font-mono text-[11.5px] text-ink3 pt-px no-underline" { (dtf(dt_of(e))) }
                        a href=(at(i)) class={"font-semibold no-underline " (tone)} { (label) }
                        span class="text-ink2 [overflow-wrap:anywhere]" {
                            a class="font-mono text-[12.5px] text-acc underline underline-offset-[3px]" href=(super::parts::sel_href(cx, e.node())) data-sel=(e.node()) { (e.node()) }
                            @match e {
                                TraceEvent::Read { file, .. } => span class="font-mono text-ink3" { " / " (file) },
                                TraceEvent::Ref { file, .. } => span class="font-mono text-ink3" { " / references/" (file) },
                                TraceEvent::Invoke { .. } => {},
                            }
                        }
                    }
                }
            }
        }
    }
}

const GW: f64 = 720.0;
const GH: f64 = 150.0;
const TMH: f64 = 200.0;

fn context_block(cx: &Cx<'_>, t: &Trace, d: &TraceDetail, step: usize) -> Markup {
    let evs = &t.events;
    let cur = evs.get(step);
    let cur_node = cur.map(TraceEvent::node);
    let (l, r, top, bottom) = (52.0, 16.0, 12.0, 24.0);
    let maxdt = num(evs
        .last()
        .map_or(0, dt_of)
        .max(d.growth.iter().map(|p| p.dt.get()).max().unwrap_or(0))
        .max(30));
    let max_in = num(d
        .growth
        .iter()
        .map(|p| p.input.get())
        .max()
        .unwrap_or(1)
        .max(1));
    let xs = |v: f64| l + (v / maxdt) * (GW - l - r);
    let ys = |v: f64| GH - bottom - (v / max_in) * (GH - top - bottom);
    let ctx_at = |dt: f64| {
        d.growth
            .iter()
            .filter(|g| num(g.dt.get()) <= dt)
            .fold(0_u64, |_, g| g.input.get())
    };
    // Context actually sent per call — never a running peak, which would hide
    // compactions. A >20% drop from the previous call marks a reset.
    let line: Vec<(f64, f64)> = d
        .growth
        .iter()
        .map(|p| (xs(num(p.dt.get())), ys(num(p.input.get()))))
        .collect();
    let mut resets: Vec<f64> = Vec::new();
    for (i, p) in d.growth.iter().enumerate() {
        if i > 0
            && let Some(prev) = d.growth.get(i - 1)
            && p.input.get() * 100 < prev.input.get() * 80
        {
            resets.push(xs(num(p.dt.get())));
        }
    }
    let area = match (line.first(), line.last()) {
        (Some(f), Some(z)) => {
            let mut pts = vec![(f.0, GH - bottom)];
            pts.extend(line.iter().copied());
            pts.push((z.0, GH - bottom));
            format!("{} Z", polyline(&pts))
        }
        _ => String::new(),
    };
    let line_d = polyline(&line);
    let cur_dt = num(cur.map_or(0, dt_of)).min(maxdt);
    let cxp = xs(cur_dt);
    let cur_in = ctx_at(cur_dt);
    // Composition: base + each skill touched so far.
    let mut touched: Vec<&SkillName> = Vec::new();
    for e in evs.iter().take(step + 1) {
        if d.skills.contains_key(e.node()) && !touched.contains(&e.node()) {
            touched.push(e.node());
        }
    }
    let mut kids: Vec<(String, u64, bool)> =
        vec![("always-on base".to_owned(), d.base_tokens.get(), true)];
    kids.extend(touched.iter().map(|n| {
        (
            n.to_string(),
            d.skills.get(*n).map_or(1, |w| w.est.get()).max(1),
            false,
        )
    }));
    let rects = squarify(
        &kids.iter().map(|k| num(k.1.max(1))).collect::<Vec<_>>(),
        GW,
        TMH,
    );
    let right_label = cxp + 6.0 > GW - r - 130.0;
    html! {
        div class="bg-p1 border border-ln rounded-[10px] px-[18px] py-4" {
            div class=(SEC_UP) { "Context sent per gateway call (cached + uncached)" }
            @if d.growth.is_empty() { p class=(NOTE) { "No gateway log for this session, so real context size is unknown." } }
            svg viewBox={"0 0 " (n(GW)) " " (n(GH))} class="chart block w-full h-auto" {
                line x1=(n(l)) y1=(n(GH - bottom)) x2=(n(GW - r)) y2=(n(GH - bottom)) stroke="var(--color-ln)" {}
                line x1=(n(l)) y1=(n(top)) x2=(n(l)) y2=(n(GH - bottom)) stroke="var(--color-ln)" {}
                @for tv in [0.25, 0.5, 0.75, 1.0] {
                    @let y = ys(max_in * tv);
                    line x1=(n(l)) y1=(n(y)) x2=(n(GW - r)) y2=(n(y)) stroke="var(--color-ln)" stroke-dasharray="2 4" opacity="0.5" {}
                    text x=(n(l - 6.0)) y=(n(y + 3.0)) text-anchor="end" class="sm" { (k1(whole(max_in * tv))) }
                }
                @if !area.is_empty() {
                    defs { clipPath id="gclip" { rect x=(n(l)) y="0" width=(n((cxp - l).max(0.0))) height=(n(GH)) {} } }
                    path d=(area) fill="var(--color-accs)" opacity="0.14" {}
                    path d=(line_d) fill="none" stroke="var(--color-acc)" opacity="0.25" stroke-width="1.6" {}
                    g clip-path="url(#gclip)" { path d=(area) fill="var(--color-accs)" opacity="0.55" {} path d=(line_d) fill="none" stroke="var(--color-acc)" stroke-width="1.8" {} }
                }
                @for e in evs {
                    @let x = xs(num(dt_of(e)).min(maxdt));
                    @let inp = ctx_at(num(dt_of(e)));
                    @let y = ys(if inp > 0 { num(inp) } else { max_in * 0.06 });
                    circle cx=(n(x)) cy=(n(y)) r="4" opacity=(if x <= cxp { "1" } else { "0.3" }) fill="var(--color-k-skill)" stroke="var(--color-bg)" stroke-width="1.5" { title { (e.node()) " (" (dtf(dt_of(e))) ")" } }
                }
                @for rx in &resets {
                    line x1=(n(*rx)) y1=(n(top)) x2=(n(*rx)) y2=(n(GH - bottom)) stroke="var(--color-warn)" stroke-width="1.5" stroke-dasharray="3 3" opacity="0.85" {}
                }
                line x1=(n(cxp)) y1=(n(top)) x2=(n(cxp)) y2=(n(GH - bottom)) stroke="var(--color-acc2)" stroke-width="1.5" stroke-dasharray="3 3" {}
                text x=(n(if right_label { GW - r - 4.0 } else { cxp + 6.0 })) y=(n(top + 12.0)) class="sm" text-anchor=(if right_label { "end" } else { "start" }) style="fill:var(--color-acc2)" { "ctx ≈ " (fmt(cur_in)) " tok" }
                text x=(n(GW - r)) y=(n(GH - bottom + 16.0)) text-anchor="end" class="sm" { (dtf(u64::try_from(format!("{maxdt:.0}").parse::<i64>().unwrap_or(0)).unwrap_or(0))) }
                text x=(n(l)) y=(n(GH - bottom + 16.0)) class="sm" { "0s" }
            }
            div class={(SEC_UP) " mt-3.5"} {
                "Context composition at step " (step + 1) "/" (evs.len()) " — ~" (fmt(cur_in)) " tok total"
                @if let Some(c) = cur_node.filter(|c| d.skills.contains_key(*c)) { ", " b class="text-acc2 normal-case" { (c) } " just added" }
            }
            svg viewBox={"0 0 " (n(GW)) " " (n(TMH))} class="chart block w-full h-auto" {
                @for ((name, v, base), q) in kids.iter().zip(&rects) {
                    @let is_new = !base && cur_node.is_some_and(|c| c.as_str() == name);
                    @let kind = cx.m.all.iter().find(|e| e.name().as_str() == name).map_or(crate::api::Kind::Unset, Entry::kind);
                    @let (x, y, w, hh) = (q.x + 1.0, q.y + 1.0, (q.w - 2.0).max(0.0), (q.h - 2.0).max(0.0));
                    g {
                        rect x=(n(x)) y=(n(y)) width=(n(w)) height=(n(hh)) rx="4" fill=(if *base { "var(--color-p2)" } else { kind.color() })
                          opacity=(if is_new { "1" } else { "0.82" }) stroke=(if is_new { "var(--color-acc2)" } else { "var(--color-bg)" }) stroke-width=(if is_new { "2.5" } else { "1" }) {
                            title { (name) " — ~" (fmt(*v)) " tok" (if is_new { " (added this step)" } else { "" }) }
                        }
                        @if w > 92.0 && hh > 30.0 {
                            @let max = usize::try_from(format!("{:.0}", (w / 7.2).floor()).parse::<i64>().unwrap_or(0)).unwrap_or(0);
                            @let shown = if name.chars().count() > max { format!("{}…", name.chars().take(max.saturating_sub(1)).collect::<String>()) } else { name.clone() };
                            text x=(n(x + 8.0)) y=(n(y + 16.0)) class="sm" style={"font-weight:600;fill:" (if *base { "var(--color-ink)" } else { "#fff" })} { (shown) (if is_new { " ●" } else { "" }) }
                            @if hh > 46.0 { text x=(n(x + 8.0)) y=(n(y + 32.0)) class="sm" style=(if *base { "" } else { "fill:rgba(255,255,255,0.8)" }) { "~" (fmt(*v)) " tok" } }
                        }
                    }
                }
            }
            @let floor = {
                let mut t = "listing".to_owned();
                if let Some(v) = d.base_parts.get("main_md") {
                    t.push_str(" + MAIN.md ");
                    t.push_str(&fmt(v.get()));
                }
                if let Some(v) = d.base_parts.get("memory_md") {
                    t.push_str(" + project MEMORY.md ");
                    t.push_str(&fmt(v.get()));
                }
                t
            };
            p class={(NOTE) " mt-2"} { "Block area ≈ SKILL.md plus the references actually read (est. tokens); the base block is the always-on floor (" (floor) " tok). The outlined block is what this step appended; hover for detail." }
        }
    }
}

const SEC_UP: &str = "font-mono font-medium text-[11px] uppercase tracking-widest text-ink3 mb-2.5";

/// The story head: the session's honest top-line numbers.
fn story(cx: &Cx<'_>, d: &TraceDetail) -> Markup {
    let turns = &d.turns;
    let calls: Vec<&LedgerCall> = turns.iter().flat_map(|t| t.calls.iter()).collect();
    let peak = d.growth.iter().map(|p| p.input.get()).max().unwrap_or(0);
    let result_tok: u64 = calls.iter().map(|c| c.est_in.get()).sum();
    let dur = turns.last().map_or_else(
        || d.events.last().map_or(0, |e| e.dt().get()),
        |t| t.dt.get(),
    );
    let resets = turns.iter().filter(|t| t.reset).count();
    let story = if let Some(ev) = d.events.first() {
        let turn_of = turns
            .iter()
            .position(|t| t.dt >= ev.dt())
            .map_or(String::new(), |i| {
                let mut part = String::new();
                part.push_str(", on turn #");
                part.push_str(&(i + 1).to_string());
                part
            });
        let mut s = format!(
            "First skill file opened at +{},{} of {} turns.",
            dtf(ev.dt().get()),
            turn_of,
            turns.len(),
        );
        if resets > 0 {
            s.push_str(" The context was reset ");
            s.push_str(&resets.to_string());
            s.push_str(if resets == 1 { " time" } else { " times" });
            s.push_str(" (compaction or /clear).");
        }
        s
    } else {
        "No skill file was read or invoked in this session.".to_owned()
    };
    let n_calls = calls.len();
    html! {
        div class={(CARD) " p-4"} {
            div class="font-mono text-[12.5px] text-ink3 mb-2" { (d.id) " on " (d.host) @if d.truncated { span class="text-warn" { " · huge transcript: tail only" } } }
            h2 class="text-lg font-semibold m-0 mb-1.5 text-ink" { (d.task) }
            p class={(NOTE) " mb-3"} { (story) }
            div class="flex gap-[22px] flex-wrap" {
                (fig_block(&k1(peak), "peak context tok", peak > 0))
                (fig_block(&fmt(u64::try_from(turns.len()).unwrap_or(u64::MAX)), "turns", false))
                (fig_block(&fmt(u64::try_from(n_calls).unwrap_or(u64::MAX)), "tool calls", false))
                (fig_block(&dtf(dur), "duration", false))
                (fig_block(&fmt(u64::try_from(d.skills.len()).unwrap_or(u64::MAX)), "skills opened", !d.skills.is_empty()))
                (fig_block(&k1(result_tok), "result tok (est)", false))
            }
            @if cx.m.live && d.sub.is_none() {
                a class="inline-block mt-3 mr-4 font-mono text-[12.5px] text-acc2 underline underline-offset-[3px]"
                  href={(cx.base) "/app/?s=" (d.id)} { "Deep dive: why the context grew, where time went →" }
            }
            @if d.sub.is_some() {
                a class="inline-block mt-3 font-mono text-[12.5px] text-acc underline underline-offset-[3px]"
                  href=(cx.ui.with(|u| { u.sub = None; u.turn = None; }).here(cx.base)) { "← back to parent session" }
            }
        }
    }
}

fn fig_block(v: &str, l: &'static str, accent: bool) -> Markup {
    html! {
        div {
            div class={"font-mono font-medium text-[19px] leading-[1.1] whitespace-nowrap " (if accent { "text-acc2" } else { "text-ink" })} { (v) }
            div class="text-[12px] text-ink3 mt-1 whitespace-nowrap" { (l) }
        }
    }
}

/// "Where the tool-result tokens went", one bar per bucket.
fn breakdown(d: &TraceDetail) -> Markup {
    let calls: Vec<&LedgerCall> = d.turns.iter().flat_map(|t| t.calls.iter()).collect();
    let mut rows: Vec<(Bucket, u64, usize)> = Bucket::ALL
        .iter()
        .map(|b| {
            let hit: Vec<&LedgerCall> = calls
                .iter()
                .copied()
                .filter(|c| bucket_of(c) == *b)
                .collect();
            let tok: u64 = hit.iter().map(|c| c.est_in.get()).sum();
            let n = hit.len();
            (*b, tok, n)
        })
        .filter(|(_, tok, _)| *tok > 0)
        .collect();
    rows.sort_by_key(|r| std::cmp::Reverse(r.1));
    let grand = rows.iter().map(|r| r.1).sum::<u64>().max(1);
    html! {
        div class={(CARD) " p-4"} {
            h3 class={(SH) " px-0 pt-0"} { "Where the " (k1(grand)) " tokens of tool results went" }
            div class="mt-2.5 flex flex-col gap-1.5" {
                @for (bk, tok, cnt) in &rows {
                    div class="grid grid-cols-[130px_minmax(0,1fr)_64px_66px] gap-2.5 items-center text-[12.5px]" {
                        span class="text-ink2 whitespace-nowrap" { (bk.label()) }
                        span class="h-1.5 rounded-[3px] bg-p3 relative" {
                            i class="absolute inset-y-0 left-0 rounded-[3px]" style={"width:" (n(100.0 * num(*tok) / num(grand))) "%;background:" (bk.color())} {}
                        }
                        span class="font-mono text-ink text-right" { (k1(*tok)) }
                        span class="font-mono text-ink3 text-right" { (cnt) " call" (if *cnt == 1 { "" } else { "s" }) }
                    }
                }
                @if rows.is_empty() { p class=(NOTE) { "no sized tool results" } }
            }
            p class={(NOTE) " mt-2.5"} { "Estimated from result text (chars/4). The tool-result slice only: system prompt, CLAUDE.md and conversation history are not in it. Reads from the skills repo count as skill content." }
        }
    }
}

/// The session in plain-language phases: stretches of turns, what happened,
/// and how far the context moved.
fn phases(d: &TraceDetail) -> Markup {
    let turns = &d.turns;
    if turns.is_empty() {
        return html! {
            div class={(CARD) " p-4"} {
                h3 class={(SH) " px-0 pt-0"} { "Phases" }
                p class={(NOTE) " mt-2"} { "no turn ledger for this session (thin usage-log card, or the transcript is unavailable)" }
            }
        };
    }
    let n = (turns.len() / 18).clamp(3, 7);
    let sz = turns.len().div_ceil(n);
    let groups: Vec<&[LedgerTurn]> = turns.chunks(sz).collect();
    html! {
        div class={(CARD) " p-4"} {
            h3 class={(SH) " px-0 pt-0"} { "Phases" }
            p class={(NOTE) " mt-1 mb-2.5"} { "Stretches of turns, summarised in words; the context line is what the gateway recorded at the start and end of the stretch." }
            ol class="list-none m-0 p-0 flex flex-col gap-0.5" {
                @for (gi, grp) in groups.iter().enumerate() {
                    @let calls: Vec<&LedgerCall> = grp.iter().flat_map(|t| t.calls.iter()).collect();
                    @let kinds = {
                        let mut k: Vec<(Bucket, usize)> = Bucket::ALL
                            .iter()
                            .map(|b| (*b, calls.iter().filter(|c| bucket_of(c) == *b).count()))
                            .filter(|(_, c)| *c > 0)
                            .collect();
                        k.sort_by_key(|x| std::cmp::Reverse(x.1));
                        k
                    };
                    @let top2 = kinds.get(..kinds.len().min(2)).unwrap_or(&kinds);
                    @let words = if top2.is_empty() {
                        "no tool calls".to_owned()
                    } else {
                        top2.iter().map(|(b, n)| format!("{} {}", n, b.label().to_lowercase())).collect::<Vec<_>>().join(", ")
                    };
                    @let c0 = grp.first().map_or(0, |t| t.pre.get());
                    @let c1 = grp.last().map_or(0, |t| t.post.get());
                    @let total = calls.len();
                    li class="grid grid-cols-[26px_minmax(0,1fr)_minmax(60px,110px)] gap-2.5 items-center py-[7px] border-t border-ln2" {
                        span class="font-mono text-[12px] text-ink3" { (gi + 1) }
                        span class="min-w-0" {
                            span class="block font-mono text-[11.5px] text-ink3" { "+" (dtf(grp.first().map_or(0, |t| t.dt.get()))) " – +" (dtf(grp.last().map_or(0, |t| t.dt.get()))) }
                            span class="block text-[13px] text-ink" { (words) }
                            span class="block font-mono text-[11.5px] text-ink2" { (total) " calls · context " (k1(c0)) " → " (k1(c1)) }
                        }
                        span class="flex h-1.5 rounded-[3px] overflow-hidden" {
                            @for (bk, cnt) in &kinds {
                                i class="h-full" style={"flex:" (cnt) ";background:" (bk.color())} title={(fmt(u64::try_from(*cnt).unwrap_or(u64::MAX))) " " (bk.label().to_lowercase())} {}
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Biggest single results the agent loaded — where churn hides.
fn hogs(d: &TraceDetail) -> Markup {
    let mut calls: Vec<&LedgerCall> = d
        .turns
        .iter()
        .flat_map(|t| t.calls.iter())
        .filter(|c| c.est_in.get() > 0)
        .collect();
    calls.sort_by_key(|c| std::cmp::Reverse(c.est_in));
    let top: Vec<&LedgerCall> = calls.into_iter().take(8).collect();
    html! {
        div class={(CARD) " p-4"} {
            h3 class={(SH) " px-0 pt-0"} { "Biggest single things the agent loaded" }
            p class={(NOTE) " mt-1 mb-2.5"} { "One row per tool result, ranked by estimated tokens." }
            div class="flex flex-col gap-1.5" {
                @for c in &top {
                    @let b = bucket_of(c);
                    @let tgt = strip_home(&c.target).replace("/mnt/", "/").replace("/root/", "");
                    @let shown: String = tgt.chars().take(96).collect();
                    div class="grid grid-cols-[74px_minmax(0,1fr)_72px] gap-2.5 items-center text-[12.5px]" {
                        span class="font-mono text-ink3 whitespace-nowrap" { (c.kind.label()) }
                        span class="min-w-0 flex items-center gap-2" {
                            span class="h-1.5 rounded-[3px] bg-p3 relative flex-none w-full" {
                                i class="absolute inset-y-0 left-0 rounded-[3px]" style={"width:" (n(100.0 * num(c.est_in.get()) / num(top.first().map_or(1, |c| c.est_in.get())))) "%;background:" (b.color())} {}
                            }
                            span class="font-mono text-[11.5px] text-ink3 truncate" title=(c.target) { (shown) }
                        }
                        span class="font-mono text-ink text-right whitespace-nowrap" { (k1(c.est_in.get())) " tok" }
                    }
                }
                @if top.is_empty() { p class=(NOTE) { "no sized tool results" } }
            }
        }
    }
}

/// The full turn ledger: every turn, expandable, filterable.
fn ledger(cx: &Cx<'_>, d: &TraceDetail) -> Markup {
    let open = cx.ui.turn;
    let f = cx.ui.tf;
    let at = |turn: Option<usize>, tf: super::ui::CallFilter| {
        cx.ui
            .with(|u| {
                u.turn = turn;
                u.tf = tf;
            })
            .here(cx.base)
    };
    html! {
        div class={(CARD) " overflow-hidden"} {
            div class="flex flex-wrap items-center gap-x-2 gap-y-1.5 px-3 py-2.5 border-b border-ln bg-p2" {
                h3 class="text-[13px] font-semibold m-0 text-ink" { "Every turn and call (" (fmt(u64::try_from(d.turns.len()).unwrap_or(u64::MAX))) ")" }
                div class="flex flex-wrap gap-1" {
                    @for flt in super::ui::CallFilter::ALL {
                        a class={"border rounded px-2 py-[3px] font-mono text-[11.5px] no-underline " (if f == flt { "border-acc bg-accs text-ink" } else { "border-ln bg-p1 text-ink3 hover:text-ink" })}
                          href=(at(open, flt)) { (flt.label()) }
                    }
                }
            }
            ol class="list-none m-0 p-0 max-h-[560px] overflow-auto" {
                @for t in &d.turns {
                    @let shown: Vec<&LedgerCall> = t.calls.iter().filter(|c| bucket_of(c).matches(f)).collect();
                    @if f != super::ui::CallFilter::All && shown.is_empty() && !t.reset { continue; }
                    @let is_open = open.is_some_and(|o| o == t.i);
                    @let delta = if t.delta.get() > 0 { format!("Δ+{}", fmt(t.delta.get())) } else { String::new() };
                    li class={"border-t border-ln2 " (if is_open { "bg-accs" } else { "" })} {
                        a class="grid grid-cols-[46px_52px_minmax(0,1fr)_auto] gap-x-2.5 items-center px-3 py-[7px] no-underline hover:bg-p2"
                          href=(at(if is_open { None } else { Some(t.i) }, f)) {
                            span class="font-mono text-[11.5px] text-ink3" { "#" (t.i + 1) }
                            span class="font-mono text-[11.5px] text-ink3" { "+" (dtf(t.dt.get())) }
                            span class="min-w-0 flex flex-wrap gap-x-2.5 items-center" {
                                @if !delta.is_empty() { span class="font-mono text-[11.5px] text-acc2" title="context increase observed at this turn" { (delta) } }
                                @if t.reset { span class="font-mono text-[11.5px] text-warn" title="context shrank sharply: compaction or /clear" { "reset" } }
                                span class="font-mono text-[12px] text-ink2" { (t.calls.len()) " call" (if t.calls.len() == 1 { "" } else { "s" }) }
                            }
                            span class="font-mono text-[11.5px] text-ink3" { "gen " (fmt(t.gen_out.get())) }
                        }
                        @if is_open {
                            div class="px-3 pb-2.5 flex flex-col gap-1" {
                                @for c in &shown {
                                    div class="grid grid-cols-[64px_minmax(0,1fr)_auto] gap-2 items-center text-[12.5px]" {
                                        span class="font-mono text-ink3" { (c.kind.label()) }
                                        span class="font-mono text-[12px] text-ink2 truncate" title=(c.target) {
                                            (c.target.chars().take(120).collect::<String>())
                                            @if c.err { b class="text-warn" { " err" } }
                                        }
                                        span class="flex gap-2.5 items-center font-mono text-[11.5px] text-ink3" {
                                            @if let Some(agent) = &c.sub {
                                                a class="text-acc underline underline-offset-[3px]" href=(cx.ui.with(|u| { u.sub = Some(agent.clone()); u.turn = None; }).here(cx.base)) { "ledger →" }
                                            }
                                            @if c.est_in.get() > 0 { span { "~" (k1(c.est_in.get())) " tok" } }
                                        }
                                    }
                                }
                                @if shown.is_empty() { p class=(NOTE) { "no calls match that filter" } }
                            }
                        }
                    }
                }
            }
            @if d.orphan_results > 0 {
                p class={(NOTE) " px-3 py-2 border-t border-ln2"} { (d.orphan_results) " tool results had no matching call in the ledgered window." }
            }
        }
    }
}

fn patterns(cx: &Cx<'_>) -> Markup {
    let mut visits: Vec<(&SkillName, u64)> = cx.m.heat.iter().map(|(k, v)| (k, *v)).collect();
    visits.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
    let mut entries: BTreeMap<&SkillName, u64> = BTreeMap::new();
    for st in &cx.m.stats {
        if let Some(e) = &st.entry {
            *entries.entry(e).or_default() += 1;
        }
    }
    let mut entries: Vec<(&SkillName, u64)> = entries.into_iter().collect();
    entries.sort_by_key(|e| std::cmp::Reverse(e.1));
    let unused: Vec<&Entry> =
        cx.m.all
            .iter()
            .filter(|e| cx.m.heat_of(e.name()) == 0)
            .collect();
    let max_v = visits.first().map_or(1, |v| v.1).max(1);
    let max_e = entries.first().map_or(1, |v| v.1).max(1);
    html! {
        div class="grid grid-cols-3 gap-3 max-[1180px]:grid-cols-1" {
            div class=(CARD) {
                h3 class=(SH) { "Most visited" } p class=(SHS) { "Sessions that touched each entry." }
                div class="px-2 pt-1 pb-2.5" {
                    @for (nm, v) in visits.iter().take(10) { (bar_row(cx, nm, 100.0 * num(*v) / num(max_v), &v.to_string(), false, true)) }
                    @if visits.is_empty() { p class=(SHS) { "no data" } }
                }
            }
            div class=(CARD) {
                h3 class=(SH) { "Entry points" } p class=(SHS) { "The first skill each session touched." }
                div class="px-2 pt-1 pb-2.5" { @for (nm, v) in &entries { (bar_row(cx, nm, 100.0 * num(*v) / num(max_e), &v.to_string(), false, true)) } }
            }
            div class=(CARD) {
                h3 class=(SH) { "Never visited (" (unused.len()) ")" }
                p class=(SHS) { "Entries no session in this window reached. Candidates for better triggers, links, or pruning." }
                div class="flex flex-wrap gap-1.5 px-4 pb-3.5" { @for e in &unused { (entry_chip(cx, e.name(), "")) } }
            }
        }
    }
}

/// The traces view. `detail` is the selected session's detail, when available.
#[must_use]
pub fn view(cx: &Cx<'_>, detail: Option<&TraceDetail>) -> Markup {
    let m = cx.m;
    let count = m.traces.len();
    let avg = if count == 0 {
        "0".to_owned()
    } else {
        format!(
            "{:.1}",
            num(m
                .stats
                .iter()
                .map(|s| u64::try_from(s.nodes.len()).unwrap_or(0))
                .sum())
                / fu(count)
        )
    };
    let invokes: usize = m.stats.iter().map(|s| s.invokes).sum();
    let refs: usize = m.stats.iter().map(|s| s.refs).sum();
    let sel = m.trace(cx.ui.trace.as_ref());
    let hidden = m.traces_total.saturating_sub(count);
    let lede = html! {
        "Each trace is one Claude Code session, rebuilt from its transcript: every tool call and result, in order, subagents included — pick a session and read it top to bottom. Only what the transcript proves; no guessed reasons or outcomes. Sessions from other machines come from the usage log."
        @if m.baby && hidden > 0 { " Baby mode hides " (hidden) " of " (m.traces_total) " sessions (showcase filter, press B)." }
    };
    html! {
        (head("traces", "What each session pulled into context", &lede, &[fig(&count, "sessions"), fig(&avg, "skills per session"), fig(&invokes, "Skill calls"), fig(&refs, "reference reads")]))
        div class="px-7 pb-8 max-[600px]:px-4" {
            @if count == 0 {
                div class="border border-ln border-l-[3px] border-l-acc bg-p1 rounded px-3.5 py-3 mb-3.5 text-ink2 text-[13.5px]" {
                    b class="text-ink" { "No sessions to show. " }
                    (if m.traces_total > 0 { "All recent sessions touched skills hidden by baby mode (press B)." } else { "No transcript in the last 600 sessions read or invoked a skill." })
                }
            }
            div class="grid grid-cols-[minmax(280px,350px)_minmax(0,1fr)] gap-3.5 items-start max-[1100px]:grid-cols-1" {
                div class="flex flex-col gap-2 max-h-[calc(100vh-180px)] overflow-auto pr-1 sticky top-2.5 max-[1100px]:static max-[1100px]:max-h-[300px]" {
                    @for (i, t) in m.traces.iter().enumerate() {
                        @let st = m.stats.get(i).cloned().unwrap_or_default();
                        @let on = sel.is_some_and(|(j, _)| j == i);
                        a href=(cx.ui.with(|u| { u.trace = Some(t.id.clone()); u.step = None; u.turn = None; u.tf = super::ui::CallFilter::All; u.sub = None; }).here(cx.base))
                          class={"flex flex-col gap-1.5 text-left border rounded px-3 py-[11px] no-underline " (if on { "border-acc bg-accs" } else { "border-ln bg-p1 hover:border-ink3" })} {
                            span class="text-sm font-medium text-ink leading-[1.35]" { (t.task) }
                            span class="font-mono text-[11.5px] text-ink3" {
                                (stamp(t.started.as_ref().map(IsoTimestamp::as_str), 16)) " · " (t.host) " · " (t.id)
                                @if !t.thin { " · " (t.model) } @else { " · thin card" }
                            }
                            span class="flex flex-wrap gap-x-3 gap-y-1 font-mono text-xs text-ink2" {
                                @if t.thin {
                                    span { (t.events.len()) " logged skill events" }
                                } @else {
                                    span { (st.nodes.len()) " skills" } span { (st.invokes) " calls" } span { (st.refs) " refs" }
                                }
                            }
                        }
                    }
                }
                @if let Some((_, t)) = sel {
                    @let step = cx.ui.step.unwrap_or(usize::MAX).min(t.events.len().saturating_sub(1));
                    div class="flex flex-col gap-3.5 min-w-0" {
                        @match detail { Some(d) => (story(cx, d)), None => p class=(NOTE) { "trace detail unavailable" } }
                        @if let Some(d) = detail {
                            @if !d.thin {
                                (replay(cx, t, step))
                                (context_block(cx, t, d, step))
                                div class="grid grid-cols-2 gap-3.5 max-[1100px]:grid-cols-1" {
                                    (breakdown(d))
                                    (phases(d))
                                }
                                (hogs(d))
                                (ledger(cx, d))
                            }
                        }
                    }
                }
            }
            h2 class="text-base font-semibold mt-7 mb-2.5" { "Patterns across " (count) " session" (if count == 1 { "" } else { "s" }) }
            (patterns(cx))
        }
    }
}

/// Drop a leading `/home/<user>/` so paths read relative to the home dir.
fn strip_home(p: &str) -> String {
    p.strip_prefix("/home/")
        .and_then(|r| r.split_once('/'))
        .map_or_else(|| p.to_owned(), |(_, rest)| rest.to_owned())
}
