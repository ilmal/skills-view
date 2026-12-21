//! The navigator view: how the skill-navigator is doing — injection share,
//! latency, ranker health and whether an injected candidate was actually
//! opened. Reads `Model::nav` (the hook logs mounted at `SKILLS_NAV_DIR`).

use maud::{Markup, html};

use super::Cx;
use super::model::fmt;
use super::parts::{CARD, Fig, SH, SHS, fig, head};
use crate::nav::{Nav, median, pct, p95};

const TH: &str =
    "font-medium text-ink3 px-2.5 py-[9px] border-b border-ln whitespace-nowrap bg-p1 sticky top-0";
const TD: &str = "px-2.5 py-[7px] border-b border-ln2 align-top";
const TR: &str = "hover:[&>td]:bg-p2";

fn bar(pct: u64, tone: &str) -> Markup {
    let w = pct.min(100);
    html! {
        span class="h-1.5 rounded-[3px] bg-p3 relative inline-block w-[120px] align-middle" {
            i class="absolute inset-y-0 left-0 rounded-[3px]" style={"width:" (w) "%" ; "background:" (tone)} {}
        }
    }
}

/// The navigator view.
#[must_use]
pub fn view(cx: &Cx<'_>) -> Markup {
    let n: &Nav = &cx.m.nav;
    let inj_share = pct(n.injected, n.rows);
    let uptake = pct(n.uptake_rows, n.injected);
    let cand_rate = pct(n.candidate_hits, n.candidates);
    let emb_share = pct(n.embeddings, n.rows);
    let lede = html! {
        "The skill-navigator pre-ranks skill docs whenever a prompt arrives or the agent starts researching, and nudges; it never blocks. "
        "Below: how often it injected, how fast, which ranker ran, and whether the agent opened a candidate within 15 minutes."
    };
    let figs = [
        Fig { value: format!("{inj_share}%"), label: "of prompts injected", tone: if n.rows == 0 { "text-ink3" } else { "text-ink" } },
        Fig { value: format!("{uptake}%"), label: "injected rows opened", tone: if n.uptake_rows == 0 { "text-ink3" } else { "text-acc" } },
        fig(&format!("{} ms", median(&n.latencies)), "median latency"),
        fig(&format!("{} ms", p95(&n.latencies)), "p95 latency"),
    ];
    let h1 = if n.rows == 0 {
        "The skill-navigator has no log rows yet".to_owned()
    } else {
        format!("Navigator: injects on {inj_share}% of {rows} prompts, {cand_rate}% of candidates opened", rows = fmt(n.rows))
    };
    let mut scores: Vec<f64> = n.top_scores.clone();
    scores.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let median_top = scores.get(scores.len() / 2).copied().unwrap_or(0.0);
    html! {
        (head("navigator", &h1, &lede, &figs))
        div class="px-7 pb-8 max-[600px]:px-4" {
            div class="grid gap-3.5 grid-cols-[minmax(0,1fr)_minmax(0,1fr)] max-[1100px]:grid-cols-1 mb-3.5" {
                div class={(CARD) " px-[18px] py-4"} {
                    h2 class=(SH) { "Ranker health" }
                    p class=(SHS) { (fmt(n.embeddings)) " embeddings · " (fmt(n.bm25)) " bm25 fallback · " (fmt(n.errors)) " errors · " (fmt(n.sessions)) " sessions" }
                    div class="grid grid-cols-2 gap-x-4 gap-y-3 text-[13px]" {
                        div { div class="text-ink3 text-[12px]" { "embeddings share" } div class="font-mono text-[18px]" { (emb_share) "%" } (bar(emb_share, "var(--color-acc2)")) }
                        div { div class="text-ink3 text-[12px]" { "embed latency p50 / p95" } div class="font-mono text-[18px]" { (median(&n.embed_latencies)) " / " (p95(&n.embed_latencies)) " ms" } }
                        div { div class="text-ink3 text-[12px]" { "injected · prompts · tool triggers" } div class="font-mono text-[18px]" { (fmt(n.injected)) " of " (fmt(n.rows)) } }
                        div { div class="text-ink3 text-[12px]" { "top-score median" } div class="font-mono text-[18px]" { (format!("{median_top:.2}")) } }
                    }
                    @for (k, inj, tot) in &n.by_trigger {
                        @let p = pct(*inj, *tot);
                        div class="mt-2 text-[12.5px] flex items-center gap-2" {
                            span class="text-ink3 w-[64px]" { (k) } (bar(p, "var(--color-ink3)")) span class="font-mono" { (p) "% (" (inj) "/" (tot) ")" }
                        }
                    }
                }
                div class={(CARD) " px-[18px] py-4"} {
                    h2 class=(SH) { "Uptake — did the agent open a candidate?" }
                    p class=(SHS) { "Opened within 15 minutes of the injection, same session. The read hook records it deterministically; the transcript scan backfills." }
                    div class="grid grid-cols-2 gap-x-4 gap-y-3 text-[13px]" {
                        div { div class="text-ink3 text-[12px]" { "injected rows opened" } div class="font-mono text-[18px]" { (n.uptake_rows) " / " (n.injected) " (" (uptake) "%)" } }
                        div { div class="text-ink3 text-[12px]" { "candidates opened" } div class="font-mono text-[18px]" { (n.candidate_hits) " / " (n.candidates) " (" (cand_rate) "%)" } }
                    }
                    @if !n.hits_by_rank.is_empty() {
                        div class="mt-3 text-[12.5px] text-ink2" {
                            "By rank: " @for (r, c) in &n.hits_by_rank { span class="font-mono mr-2.5" { "#" (r) " → " (c) } }
                        }
                    }
                    p class="text-[12.5px] text-ink3 mt-3 mb-0" {
                        (fmt(n.read_rows)) " Read-hook rows recorded"
                        @if n.injected == 0 { ". Nothing was injected yet, so uptake is 0 by construction." }
                    }
                }
            }
            h2 class="text-base font-semibold mt-6 mb-2.5" { "Recent injections" }
            @if n.recent.is_empty() {
                p class="text-ink2 text-[13.5px]" { "No injected navigations in the log yet. Each injected prompt shows its candidates and whether one was opened." }
            } @else {
                div class={(CARD) " overflow-x-auto"} {
                    table class="w-full border-collapse text-[13px]" {
                        thead { tr {
                            th class={(TH) " text-left"} { "When" }
                            th class={(TH) " text-left"} { "Session" }
                            th class={(TH) " text-left"} { "Trigger" }
                            th class={(TH) " text-left"} { "Ranker" }
                            th class={(TH) " text-right"} { "Top" }
                            th class={(TH) " text-right"} { "ms" }
                            th class={(TH) " text-left"} { "Candidates (✓ = opened)" }
                        } }
                        tbody {
                            @for r in n.recent.iter().rev() {
                                tr class=(TR) {
                                    td class={(TD) " font-mono whitespace-nowrap"} { (r.ts.get(5..16).unwrap_or(&r.ts)) }
                                    td class={(TD) " font-mono"} { (r.session) }
                                    td class={(TD) " text-ink2"} { (r.trigger) }
                                    td class={(TD) " font-mono"} { (r.ranker) }
                                    td class={(TD) " text-right font-mono"} { (format!("{:.2}", r.top_score)) }
                                    td class={(TD) " text-right font-mono"} { (r.ms) }
                                    td class={(TD)} {
                                        span class="flex flex-wrap gap-x-2.5 gap-y-1" {
                                            @for (i, c) in r.candidates.iter().enumerate() {
                                                @let hit = r.hit == Some(i);
                                                span class={"font-mono text-[12px] whitespace-nowrap " (if hit { "text-acc font-medium" } else { "text-ink3" })} { (c) @if hit { " ✓" } }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
