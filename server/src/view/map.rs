//! The map: root → groups → entries → reference files, as a tree or radial
//! layout in world coordinates. The client only moves the camera.

use std::collections::{BTreeSet, HashMap};
use std::f64::consts::PI;

use maud::{Markup, html};

use super::Cx;
use super::geom::{P, edge, n};
use super::model::{Entry, ROOT, RULE, fmt, k1};
use super::parts::{glyph, icon};
use super::ui::{Group, Layout};
use crate::api::Kind;
use crate::types::SkillName;

/// `usize` as a float, for geometry.
#[must_use]
pub fn fu(v: usize) -> f64 {
    f64::from(u32::try_from(v).unwrap_or(u32::MAX))
}

/// A map group.
pub struct G<'a> {
    /// Stable key (kind or area).
    pub key: String,
    /// Label.
    pub label: String,
    /// Node colour.
    pub color: &'static str,
    /// Entries, by name.
    pub items: Vec<&'a Entry>,
}

enum Leaf<'a> {
    Gap,
    Folded(usize),
    Entry(&'a Entry),
    File(&'a Entry, String),
}

/// Positions keyed `root`, `g:<key>`, `e:<name>`, `f:<name>/<file>`.
pub struct Layed<'a> {
    /// Groups in order.
    pub groups: Vec<G<'a>>,
    /// Positions.
    pub pos: HashMap<String, P>,
    /// Radial or tree.
    pub radial: bool,
    /// World bounds: x, y, w, h.
    pub bbox: (f64, f64, f64, f64),
    /// File leaves: entry, file.
    files: Vec<(&'a Entry, String)>,
}

/// Groups of `list` per the UI grouping.
#[must_use]
pub fn groups<'a>(cx: &Cx<'a>, list: &[&'a Entry]) -> Vec<G<'a>> {
    let sorted = |mut v: Vec<&'a Entry>| {
        v.sort_by(|a, b| a.name().cmp(b.name()));
        v
    };
    match cx.ui.group {
        Group::Kind => Kind::ORDER
            .into_iter()
            .map(|k| G {
                key: k.as_str().to_owned(),
                label: k.plural().to_owned(),
                color: k.color(),
                items: sorted(list.iter().copied().filter(|e| e.kind() == k).collect()),
            })
            .filter(|g| !g.items.is_empty())
            .collect(),
        Group::Area => {
            cx.m.areas
                .iter()
                .map(|a| G {
                    key: a.to_string(),
                    label: a.to_string(),
                    color: "var(--color-ink2)",
                    items: sorted(list.iter().copied().filter(|e| e.s.domain == *a).collect()),
                })
                .filter(|g| !g.items.is_empty())
                .collect()
        }
    }
}

fn group_key(cx: &Cx<'_>, e: &Entry) -> String {
    match cx.ui.group {
        Group::Kind => e.kind().as_str().to_owned(),
        Group::Area => e.s.domain.to_string(),
    }
}

const ROW_H: f64 = 26.0;
const TREE_X: [f64; 4] = [0.0, 190.0, 400.0, 870.0];

/// Lay out the visible entries.
#[must_use]
pub fn layout<'a>(cx: &Cx<'a>) -> Layed<'a> {
    let list: Vec<&Entry> =
        cx.m.all
            .iter()
            .filter(|e| !cx.ui.hide.contains(&e.kind()))
            .collect();
    let groups = groups(cx, &list);
    let mut leaves = Vec::new();
    for (gi, g) in groups.iter().enumerate() {
        if gi > 0 {
            leaves.push(Leaf::Gap);
        }
        if cx.ui.fold.contains(&g.key) {
            leaves.push(Leaf::Folded(gi));
            continue;
        }
        for e in &g.items {
            if cx.ui.refs && !e.s.references.is_empty() {
                leaves.extend(e.s.references.iter().map(|f| Leaf::File(e, f.to_string())));
            } else {
                leaves.push(Leaf::Entry(e));
            }
        }
    }
    let radial = cx.ui.layout == Layout::Radial;
    let count = fu(leaves.len().max(1));
    let (rg, re) = (150.0, f64::max(330.0, count * 9.0));
    let rf = re + 330.0;
    let ring = [0.0, rg, re, rf];
    let at = |i: usize, lvl: usize| -> P {
        let x = TREE_X.get(lvl).copied().unwrap_or(0.0);
        if radial {
            P::polar(
                fu(i) / count * 2.0 * PI - PI / 2.0,
                ring.get(lvl).copied().unwrap_or(0.0),
            )
        } else {
            P::xy(x, fu(i) * ROW_H)
        }
    };
    let avg = |ps: &[P], lvl: usize| -> P {
        if ps.is_empty() {
            return P::default();
        }
        if radial {
            let (sx, sy) = ps
                .iter()
                .fold((0.0, 0.0), |(x, y), p| (x + p.a.cos(), y + p.a.sin()));
            P::polar(sy.atan2(sx), ring.get(lvl).copied().unwrap_or(0.0))
        } else {
            let lo = ps.iter().map(|p| p.y).fold(f64::MAX, f64::min);
            let hi = ps.iter().map(|p| p.y).fold(f64::MIN, f64::max);
            P::xy(
                TREE_X.get(lvl).copied().unwrap_or(0.0),
                f64::midpoint(lo, hi),
            )
        }
    };
    let mut pos: HashMap<String, P> = HashMap::new();
    let mut ents: Vec<(&Entry, Vec<P>)> = Vec::new();
    let mut files = Vec::new();
    for (i, l) in leaves.iter().enumerate() {
        match l {
            Leaf::Gap => {}
            Leaf::Folded(gi) => {
                if let Some(g) = groups.get(*gi) {
                    pos.insert(format!("g:{}", g.key), at(i, 1));
                }
            }
            Leaf::Entry(e) => {
                pos.insert(format!("e:{}", e.name()), at(i, 2));
            }
            Leaf::File(e, f) => {
                let p = at(i, 3);
                pos.insert(format!("f:{}/{f}", e.name()), p);
                match ents.iter_mut().find(|(x, _)| x.name() == e.name()) {
                    Some((_, v)) => v.push(p),
                    None => ents.push((e, vec![p])),
                }
                files.push((*e, f.clone()));
            }
        }
    }
    for (e, ps) in &ents {
        pos.insert(format!("e:{}", e.name()), avg(ps, 2));
    }
    for g in &groups {
        let k = format!("g:{}", g.key);
        if !pos.contains_key(&k) {
            let ps: Vec<P> = g
                .items
                .iter()
                .filter_map(|e| pos.get(&format!("e:{}", e.name())).copied())
                .collect();
            pos.insert(k, avg(&ps, 1));
        }
    }
    let gps: Vec<P> = groups
        .iter()
        .filter_map(|g| pos.get(&format!("g:{}", g.key)).copied())
        .collect();
    let root = if radial {
        P::default()
    } else {
        P {
            x: 0.0,
            ..avg(&gps, 0)
        }
    };
    pos.insert("root".to_owned(), root);
    let bbox = if radial {
        (-rf - 300.0, -rf - 300.0, 2.0 * rf + 600.0, 2.0 * rf + 600.0)
    } else {
        let lo = pos.values().map(|p| p.y).fold(f64::MAX, f64::min);
        let hi = pos.values().map(|p| p.y).fold(f64::MIN, f64::max);
        (
            -40.0,
            lo - 50.0,
            if cx.ui.refs { 1180.0 } else { 820.0 },
            hi - lo + 100.0,
        )
    };
    Layed {
        groups,
        pos,
        radial,
        bbox,
        files,
    }
}

/// What to emphasise.
#[derive(Default)]
pub struct Hi {
    /// Entries kept bright.
    pub all: BTreeSet<SkillName>,
    /// Entries on the path (accent).
    pub path: BTreeSet<SkillName>,
    /// `name/file` keys lit.
    pub files: BTreeSet<String>,
    /// `a>b` cross-links lit.
    pub links: BTreeSet<String>,
}

/// Highlight for a selected entry.
#[must_use]
pub fn hi_for(e: &Entry) -> Hi {
    let n = e.name();
    Hi {
        all: std::iter::once(n.clone())
            .chain(e.out.iter().cloned())
            .chain(e.inbound.iter().cloned())
            .collect(),
        path: std::iter::once(n.clone()).collect(),
        files: e.s.references.iter().map(|f| format!("{n}/{f}")).collect(),
        links: e
            .out
            .iter()
            .map(|o| format!("{n}>{o}"))
            .chain(e.inbound.iter().map(|i| format!("{i}>{n}")))
            .collect(),
    }
}

/// Highlight for a search.
#[must_use]
pub fn hi_search(cx: &Cx<'_>, q: &str) -> Option<Hi> {
    let q = q.trim().to_lowercase();
    if q.is_empty() {
        return None;
    }
    let m: Vec<&Entry> = cx.m.all.iter().filter(|e| e.matches(&q)).collect();
    Some(Hi {
        all: m.iter().map(|e| e.name().clone()).collect(),
        path: m.iter().map(|e| e.name().clone()).collect(),
        files: m
            .iter()
            .flat_map(|e| {
                let q = q.clone();
                e.s.references
                    .iter()
                    .filter(move |f| f.as_str().to_lowercase().contains(&q))
                    .map(|f| format!("{}/{f}", e.name()))
            })
            .collect(),
        links: BTreeSet::new(),
    })
}

fn label_at(p: P, radial: bool, gap: f64, body: &Markup, class: &str, style: &str) -> Markup {
    if !radial {
        return html! { text x=(n(p.x + gap)) y=(n(p.y + 4.0)) class=(class) style=(style) { (body) } };
    }
    let left = p.a.cos() < 0.0;
    let deg = p.a.to_degrees() + if left { 180.0 } else { 0.0 };
    html! {
        text transform={"translate(" (n(p.x)) "," (n(p.y)) ") rotate(" (n(deg)) ")"} x=(n(if left { -gap } else { gap })) y="4"
          text-anchor=(if left { "end" } else { "start" }) class=(class) style=(style) { (body) }
    }
}

fn lbl_w(s: &str) -> f64 {
    fu(s.chars().count()) * 7.6
}

/// Tooltip text for an entry.
#[must_use]
pub fn tip(cx: &Cx<'_>, e: &Entry) -> String {
    let h = cx.m.heat_of(e.name());
    let seen = if h > 0 {
        format!(" · {h} trace{}", if h > 1 { "s" } else { "" })
    } else {
        String::new()
    };
    format!(
        "{} · {}\n{} lines · ~{} tok · {} refs{seen}",
        e.name(),
        e.kind().label(),
        fmt(e.lines()),
        e.tok,
        e.s.references.len()
    )
}

/// The map view.
#[must_use]
pub fn view(cx: &Cx<'_>) -> Markup {
    let l = layout(cx);
    let hi = if cx.ui.q.trim().is_empty() {
        cx.ui.sel.as_ref().and_then(|s| cx.m.get(s)).map(hi_for)
    } else {
        hi_search(cx, &cx.ui.q)
    };
    let hi = hi.as_ref();
    let dim = |nm: &SkillName| {
        if hi.is_none_or(|h| h.all.contains(nm)) {
            ""
        } else {
            "dimmed"
        }
    };
    let lit = |nm: &SkillName| hi.is_some_and(|h| h.path.contains(nm));
    let get = |k: &str| l.pos.get(k).copied().unwrap_or_default();
    let root = get("root");
    let (bx, by, bw, bh) = l.bbox;
    let camkey = format!("{:?}{:?}{}", cx.ui.layout, cx.ui.group, cx.ui.refs);
    let matches = if cx.ui.q.trim().is_empty() {
        None
    } else {
        hi.map(|h| h.all.len())
    };
    let shown: Vec<&Entry> = l
        .groups
        .iter()
        .filter(|g| !cx.ui.fold.contains(&g.key))
        .flat_map(|g| g.items.iter().copied())
        .collect();
    html! {
        div class="relative h-full overflow-hidden bg-[radial-gradient(circle,#2a2a2a_1px,transparent_1.2px)] bg-size-[22px_22px]" {
            div id="mapc" class="absolute inset-0" {
                svg id="msvg" role="img" aria-label="Knowledge map. Drag to pan, scroll to zoom." data-bbox={(n(bx)) " " (n(by)) " " (n(bw)) " " (n(bh))} data-camkey=(camkey) data-radial[l.radial]
                  class="map w-full h-full block cursor-grab touch-none select-none" {
                    defs { marker id="ah2" viewBox="0 0 8 8" refX="6" refY="4" markerWidth="6" markerHeight="6" orient="auto" { path d="M0,0 L8,4 L0,8 z" fill="var(--color-acc2)" {} } }
                    g id="vp" {
                        @for g in &l.groups {
                            path data-k={"g:" (g.key)} d=(edge(root, get(&format!("g:{}", g.key)), l.radial)) fill="none" stroke="var(--color-ln)" stroke-width="1.6" {}
                        }
                        @for g in l.groups.iter().filter(|g| !cx.ui.fold.contains(&g.key)) {
                            @for e in &g.items {
                                path data-k={"g:" (g.key) " e:" (e.name())} class=(dim(e.name()))
                                  d=(edge(get(&format!("g:{}", g.key)), get(&format!("e:{}", e.name())), l.radial)) fill="none"
                                  stroke=(if lit(e.name()) { "var(--color-acc2)" } else { "var(--color-ln)" }) stroke-width=(if lit(e.name()) { "2" } else { "1.3" }) {}
                            }
                        }
                        @for (e, f) in l.files.iter().filter(|(e, _)| shown.iter().any(|s| s.name() == e.name())) {
                            @let id = format!("{}/{f}", e.name());
                            @let ep = get(&format!("e:{}", e.name()));
                            @let fp = get(&format!("f:{id}"));
                            @let on = hi.is_some_and(|h| h.files.contains(&id));
                            @let off = lbl_w(e.name().as_str()) + 90.0;
                            @let st = if l.radial { P::polar(ep.a, ep.r + off) } else { P::xy(ep.x + off, ep.y) };
                            @let fe = if l.radial { P::polar(fp.a, fp.r - 8.0) } else { P::xy(fp.x - 8.0, fp.y) };
                            path data-k={"e:" (e.name()) " f:" (id)} class=(dim(e.name())) d=(edge(st, fe, l.radial)) fill="none"
                              stroke=(if on { "var(--color-acc2)" } else { "var(--color-ln)" }) stroke-width=(if on { "2" } else { "1.1" }) {}
                            g data-k={"f:" (id)} class={"fl " (dim(e.name()))} {
                                circle cx=(n(fp.x)) cy=(n(fp.y)) r="3.2" fill=(if on { "var(--color-acc2)" } else { "var(--color-ink3)" }) {}
                                (label_at(fp, l.radial, 8.0, &html! { "references/" (f) }, "sm", if on { "fill:var(--color-acc2)" } else { "" }))
                            }
                        }
                        @if cx.ui.links {
                            @for e in &shown {
                                @for o in &e.out {
                                    @if let (Some(a), Some(b)) = (l.pos.get(&format!("e:{}", e.name())), l.pos.get(&format!("e:{o}"))) {
                                        @let on = hi.is_some_and(|h| h.links.contains(&format!("{}>{o}", e.name())));
                                        @let d = if l.radial {
                                            let (cxp, cyp) = (f64::midpoint(a.x, b.x) * 0.35, f64::midpoint(a.y, b.y) * 0.35);
                                            let k = if a.r > 0.0 { (a.r - 9.0) / a.r } else { 1.0 };
                                            format!("M{},{} Q{},{} {},{}", n(a.x * k), n(a.y * k), n(cxp), n(cyp), n(b.x * k), n(b.y * k))
                                        } else {
                                            let bend = f64::min(120.0, 20.0 + (b.y - a.y).abs() * 0.35);
                                            format!("M{},{} C{},{} {},{} {},{}", n(a.x - 8.0), n(a.y), n(a.x - bend), n(a.y), n(b.x - bend), n(b.y), n(b.x - 9.0), n(b.y))
                                        };
                                        path data-k={"e:" (e.name()) " e:" (o)} d=(d) fill="none" stroke="var(--color-acc2)"
                                          stroke-width=(if on { "2.2" } else { "1.3" }) stroke-dasharray=(if on { "" } else { "5 4" })
                                          opacity=(if hi.is_some() && !on { "0.1" } else if on { "1" } else { "0.6" }) marker-end="url(#ah2)" {}
                                    }
                                }
                            }
                        }
                        g data-k="root" {
                            circle cx=(n(root.x)) cy=(n(root.y)) r="9" fill="var(--color-ink2)" {}
                            text x=(n(root.x)) y=(n(root.y - 18.0)) text-anchor="middle" class="ar" { (ROOT) }
                        }
                        @for g in &l.groups {
                            @let p = get(&format!("g:{}", g.key));
                            @let folded = cx.ui.fold.contains(&g.key);
                            @let lab = format!("{} {}", g.label, g.items.len());
                            @let href = cx.ui.with(|u| { if folded { u.fold.remove(&g.key); } else { u.fold.insert(g.key.clone()); } }).here(cx.base);
                            a href=(href) class="gn" data-g=(g.key) data-k={"g:" (g.key)} aria-label={(if folded { "Expand " } else { "Collapse " }) (g.label)} {
                                rect x=(n(p.x - lbl_w(&lab) / 2.0 - 8.0)) y=(n(p.y - 32.0)) width=(n(lbl_w(&lab) + 16.0)) height="46" fill="transparent" {}
                                circle cx=(n(p.x)) cy=(n(p.y)) r=(if folded { "11" } else { "8" }) fill=(g.color) stroke="var(--color-bg)" stroke-width="2" {}
                                @if folded { text x=(n(p.x)) y=(n(p.y + 4.5)) text-anchor="middle" class="plus" { "+" } }
                                text x=(n(p.x)) y=(n(p.y - 16.0)) text-anchor="middle" class="ar" { (lab) }
                            }
                        }
                        @for e in &shown {
                            (node(cx, e, &l, hi))
                        }
                    }
                }
            }
            (hud(cx, matches))
            div class="absolute right-2.5 bottom-2.5 flex flex-col gap-2 items-end pointer-events-none transition-[right] duration-200 min-[821px]:[body:has(#ins[data-open])_&]:right-[430px]" {
                div class={(HUD) " p-1 max-[900px]:hidden"} {
                    svg id="mini" aria-hidden="true" viewBox={(n(bx)) " " (n(by)) " " (n(bw)) " " (n(bh))} class="w-[220px] h-[150px] block cursor-pointer touch-none overflow-hidden" {
                        @for g in &l.groups {
                            @let p = get(&format!("g:{}", g.key));
                            path d=(edge(root, p, l.radial)) stroke="#555" stroke-width="3" fill="none" {}
                            @if !cx.ui.fold.contains(&g.key) {
                                @for e in &g.items { path d=(edge(p, get(&format!("e:{}", e.name())), l.radial)) stroke="#444" stroke-width="2" fill="none" {} }
                            }
                            circle cx=(n(p.x)) cy=(n(p.y)) r="14" fill=(g.color) {}
                        }
                        @for e in &shown {
                            @let p = get(&format!("e:{}", e.name()));
                            @let sel = cx.ui.sel.as_ref() == Some(e.name());
                            circle cx=(n(p.x)) cy=(n(p.y)) r=(if sel { "22" } else { "11" }) fill=(if sel { "#fff" } else { e.kind().color() })
                              opacity=(if hi.is_some_and(|h| !h.all.contains(e.name())) { "0.25" } else { "1" }) {}
                        }
                        rect id="minirect" fill="rgba(0,120,212,.12)" stroke="var(--color-acc)" vector-effect="non-scaling-stroke" stroke-width="1.5" {}
                    }
                }
                div class={(HUD) " gap-0.5 p-[3px]"} {
                    button type="button" class=(HB) data-zoom="out" aria-label="Zoom out" { "−" }
                    span id="zpct" class="font-mono text-xs text-ink2 min-w-11 text-center" { "100%" }
                    button type="button" class=(HB) data-zoom="in" aria-label="Zoom in" { "+" }
                    button type="button" class=(HB) data-zoom="fit" { "Fit" }
                }
            }
        }
    }
}

fn node(cx: &Cx<'_>, e: &Entry, l: &Layed<'_>, hi: Option<&Hi>) -> Markup {
    let Some(&p) = l.pos.get(&format!("e:{}", e.name())) else {
        return html! {};
    };
    let lines = e.lines();
    let r = 5.0 + fu(usize::try_from(lines).unwrap_or(usize::MAX)).sqrt() / 9.0;
    let sel = cx.ui.sel.as_ref() == Some(e.name());
    let lit = hi.is_some_and(|h| h.path.contains(e.name()));
    let dim = if hi.is_none_or(|h| h.all.contains(e.name())) {
        ""
    } else {
        " dimmed"
    };
    let hv = if cx.ui.heat {
        cx.m.heat_of(e.name())
    } else {
        0
    };
    let over = lines > RULE;
    let stroke = if over {
        "var(--color-warn)"
    } else if lit {
        "var(--color-acc2)"
    } else {
        "var(--color-bg)"
    };
    let sw = if over || lit { "2.2" } else { "1.6" };
    let mut nb: Vec<String> = vec![format!("e:{}", e.name()), format!("g:{}", group_key(cx, e))];
    nb.extend(
        e.out
            .iter()
            .chain(e.inbound.iter())
            .map(|o| format!("e:{o}")),
    );
    nb.extend(e.s.references.iter().map(|f| format!("f:{}/{f}", e.name())));
    let href = if sel {
        cx.ui.with(|u| u.sel = None).here(cx.base)
    } else {
        super::parts::sel_href(cx, e.name())
    };
    let label = html! {
        (e.name()) " "
        tspan class="sm" {
            tspan style=(if over { "fill:var(--color-warn)" } else { "" }) { (k1(lines)) " ln" }
            @if hv > 0 { " " tspan style="fill:var(--color-acc2)" { "×" (hv) } }
        }
    };
    html! {
        a href=(href) class={"nd" (dim) (if sel { " sel" } else { "" })} data-n=(e.name()) data-k={"e:" (e.name())} data-nb=(nb.join(" "))
          data-x=(n(p.x)) data-y=(n(p.y)) data-tip=(tip(cx, e)) aria-label=(e.name()) {
            @if sel { circle cx=(n(p.x)) cy=(n(p.y)) r=(n(r + 7.0)) fill="none" stroke="var(--color-acc)" stroke-width="2" {} }
            @if hv > 0 { circle cx=(n(p.x)) cy=(n(p.y)) r=(n(r + 5.0 + super::model::num(hv) * 3.0)) fill="var(--color-acc2)" opacity=".18" {} }
            @if e.kind() == Kind::Skill {
                rect x=(n(p.x - r)) y=(n(p.y - r)) width=(n(2.0 * r)) height=(n(2.0 * r)) rx="2.5" fill=(e.kind().color()) stroke=(stroke) stroke-width=(sw) {}
            } @else {
                circle cx=(n(p.x)) cy=(n(p.y)) r=(n(r)) fill=(e.kind().color()) stroke=(stroke) stroke-width=(sw) {}
            }
            (label_at(p, l.radial, r + 7.0, &label, "", if lit || sel { "fill:#fff" } else { "" }))
        }
    }
}

/// HUD panel.
pub const HUD: &str = "pointer-events-auto flex flex-wrap items-center gap-1.5 bg-[rgba(24,24,24,.94)] border border-ln rounded-md p-[5px] shadow-[0_6px_20px_rgba(0,0,0,.35)] backdrop-blur-sm";
/// HUD button.
pub const HB: &str = "inline-flex items-center justify-center gap-1.5 border border-transparent bg-transparent text-ink2 rounded min-h-[30px] min-w-[30px] px-2 cursor-pointer text-[13px] no-underline hover:bg-p2 hover:text-ink data-on:bg-accs data-on:text-white data-on:border-acc";
const SEG: &str = "inline-flex border border-ln rounded overflow-hidden [&>a]:px-3 [&>a]:min-h-[30px] [&>a]:inline-flex [&>a]:items-center [&>a]:text-[13px] [&>a]:text-ink2 [&>a]:no-underline [&>a+a]:border-l [&>a+a]:border-ln [&>a[aria-current=true]]:bg-accs [&>a[aria-current=true]]:text-white";

fn hud(cx: &Cx<'_>, matches: Option<usize>) -> Markup {
    let ui = cx.ui;
    let toggle = |name: &'static str, on: bool, f: fn(&mut super::ui::Ui)| {
        html! {
            a href=(ui.with(f).here(cx.base)) role="checkbox" aria-checked=(on)
              class="inline-flex items-center gap-[7px] rounded-md px-2.5 min-h-[30px] text-ink2 no-underline hover:text-ink" {
                span class={"inline-block w-[13px] h-[13px] rounded-[3px] border " (if on { "bg-acc border-acc" } else { "border-ink3" })} {}
                (name)
            }
        }
    };
    let cur = |b: bool| if b { "true" } else { "false" };
    html! {
        div class="absolute top-2.5 inset-x-2.5 flex flex-wrap gap-2 pointer-events-none items-start transition-[left,right] duration-200 min-[821px]:[body:has(#ins[data-open])_&]:right-[430px] min-[821px]:[body:has(#ex[data-open])_&]:left-[310px]" {
            div class=(HUD) {
                button type="button" class=(HB) data-panel="ex" title="Explorer" { (icon("files")) span class="max-[600px]:hidden" { "Files" } }
                div class=(SEG) role="group" aria-label="Layout" {
                    a href=(ui.with(|u| u.layout = Layout::Tree).here(cx.base)) aria-current=(cur(ui.layout == Layout::Tree)) { "Tree" }
                    a href=(ui.with(|u| u.layout = Layout::Radial).here(cx.base)) aria-current=(cur(ui.layout == Layout::Radial)) { "Radial" }
                }
                div class=(SEG) role="group" aria-label="Group by" {
                    a href=(ui.with(|u| { u.group = Group::Kind; u.fold.clear(); }).here(cx.base)) aria-current=(cur(ui.group == Group::Kind)) { "By type" }
                    a href=(ui.with(|u| { u.group = Group::Area; u.fold.clear(); }).here(cx.base)) aria-current=(cur(ui.group == Group::Area)) { "By area" }
                }
            }
            div class=(HUD) {
                @for k in Kind::ORDER {
                    @let shown = !ui.hide.contains(&k);
                    @let visible_kinds = Kind::ORDER.len() - ui.hide.len();
                    @let href = ui.with(|u| { if shown && visible_kinds > 1 { u.hide.insert(k); } else { u.hide.remove(&k); } }).here(cx.base);
                    a href=(href) title=(k.blurb()) aria-pressed=(cur(shown))
                      class={"inline-flex items-center gap-[7px] rounded px-2.5 min-h-[30px] text-[13px] no-underline " (if shown { "text-ink" } else { "text-ink3 opacity-55" })} {
                        (glyph(k, 8)) (k.chip()) b class="font-mono font-normal text-xs text-ink3" { (cx.m.count(k)) }
                    }
                }
            }
            div class={(HUD) " ml-auto max-[900px]:ml-0"} {
                form method="get" action=(ui.here(cx.base)) data-live="q" class="relative" role="search" {
                    @for (k, v) in ui.pairs() { @if k != "q" { input type="hidden" name=(k) value=(v); } }
                    input id="mapq" name="q" type="search" value=(ui.q) placeholder="Find… (Enter zooms)" aria-label="Find in map" autocomplete="off"
                      class="text-sm text-ink bg-p1 border border-ln rounded px-2.5 min-h-8 w-[190px] max-[600px]:w-[150px] focus:outline-none focus:border-acc";
                    @if let Some(c) = matches { span class="absolute right-2 top-1/2 -translate-y-1/2 text-[11.5px] text-acc2 pointer-events-none" { (c) " match" (if c == 1 { "" } else { "es" }) } }
                }
                (toggle("links", ui.links, |u| u.links = !u.links))
                (toggle("references", ui.refs, |u| u.refs = !u.refs))
                (toggle("heat", ui.heat, |u| u.heat = !u.heat))
                button type="button" class=(HB) data-panel="ins" title="Details" { (icon("panel")) span class="max-[600px]:hidden" { "Details" } }
            }
        }
        div class={(HUD) " absolute left-2.5 bottom-2.5 gap-x-3.5 gap-y-1 px-3 py-[7px] text-[12.5px] text-ink2 max-w-[calc(100%-300px)] max-[900px]:hidden transition-[left] duration-200 min-[821px]:[body:has(#ex[data-open])_&]:left-[310px]"} {
            span class="inline-flex items-center gap-[7px]" { (glyph(Kind::Skill, 10)) "skill: run it" }
            span class="inline-flex items-center gap-[7px]" { (glyph(Kind::Map, 10)) "knowledge: read it" }
            span class="inline-flex items-center gap-[7px]" { i class="w-2.5 h-2.5 rounded-full border-2 border-warn inline-block" {} ">" (RULE) " lines" }
            span class="inline-flex items-center gap-[7px]" { i class="w-[18px] border-t-2 border-dashed border-acc2 inline-block" {} "links to" }
            span class="text-ink3 text-xs basis-full" { "drag to pan · scroll or pinch to zoom · double-click to focus · click a group to fold" }
        }
    }
}
