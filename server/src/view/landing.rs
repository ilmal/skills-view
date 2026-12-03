//! The public landing page: a short write-up with the live demo framed in it.
//! Figures (kind counts, the listing bar) are computed from the snapshot the
//! demo runs on, which the caller passes in.

use maud::{DOCTYPE, Markup, html};

use super::model::{Snapshot, fmt};
use super::parts::{FAVICON, logo};
use crate::api::Kind;

/// The public repository.
const REPO: &str = "https://github.com/ilmal/skills-view";
const FONTS: &str = "https://fonts.googleapis.com/css2?family=Inter+Tight:wght@600;700&family=Inter:wght@400;500;600&family=JetBrains+Mono:wght@400;500&display=swap";

const COL: &str = "max-w-[680px] mx-auto px-[max(5vw,18px)]";
const WIDE: &str = "max-w-[1120px] mx-auto px-[max(4vw,16px)]";
const NAV_LINK: &str = "inline-flex items-center min-h-10 px-3 py-2 rounded-md text-[14.5px] no-underline text-l-ink2 hover:bg-l-p1 hover:text-l-ink max-[640px]:hidden";
const NAV_CTA: &str = "inline-flex items-center min-h-10 px-3 py-2 rounded-md text-[14.5px] no-underline bg-acc text-white ml-1.5 hover:bg-[#1087e6]";
const LINK: &str = "text-acc2 underline-offset-[3px] hover:text-[#7cc2ff]";
const CODE: &str = "font-mono text-[.86em] bg-l-p2 border border-l-ln2 rounded px-[5px] py-px [overflow-wrap:anywhere]";
const H2: &str = "font-display font-bold text-[clamp(26px,3vw,32px)] leading-[1.15] tracking-[-0.02em] mt-16 mb-3.5 [text-wrap:balance] first:mt-0";
const P: &str = "m-0 mb-[18px]";
const BTN: &str = "inline-flex items-center gap-2 min-h-11 px-[18px] rounded-[7px] font-semibold text-[15px] no-underline border border-l-ln bg-l-p1 text-l-ink hover:border-l-ink3";
const BTN_PRI: &str = "inline-flex items-center gap-2 min-h-11 px-[18px] rounded-[7px] font-semibold text-[15px] no-underline border border-acc bg-acc text-white hover:bg-[#1087e6]";
const SEE: &str = "text-[14.5px] -mt-1 mb-[18px] [&_a]:no-underline [&_a]:after:content-['_→']";
const FIGCAP: &str = "text-sm text-l-ink3 mt-2.5";
const TAB: &str = "inline-flex items-center min-h-[34px] px-3 py-[5px] rounded-full border border-l-ln text-[13.5px] font-medium text-l-ink2 no-underline hover:text-white hover:border-acc hover:bg-accs";

/// Kind, label, blurb, colour, square.
const KINDS: [(Kind, &str, &str, &str, bool); 6] = [
    (
        Kind::Skill,
        "Skills",
        "A task you ask for. Claude runs the procedure.",
        "#3794ff",
        true,
    ),
    (
        Kind::Runbook,
        "Runbooks",
        "Step-by-step diagnosis for a known kind of ticket.",
        "#3fae96",
        false,
    ),
    (
        Kind::Gotcha,
        "Gotchas",
        "Project traps to know before touching code or data.",
        "#d4a42a",
        false,
    ),
    (
        Kind::Guide,
        "Guides",
        "Cross-project practice: how to do a kind of work well.",
        "#d7ba7d",
        false,
    ),
    (
        Kind::Map,
        "System maps",
        "How a system, machine or repo is wired.",
        "#b180d7",
        false,
    ),
    (
        Kind::Reference,
        "References",
        "A domain knowledge base: pricing, APIs, services.",
        "#4fc1ff",
        false,
    ),
];

fn code(s: &str) -> Markup {
    html! { code class=(CODE) { (s) } }
}

fn kinds_grid(snap: &Snapshot) -> Markup {
    let skills = snap.skills.skills.as_slice();
    html! {
        div class="grid grid-cols-2 gap-2.5 max-[640px]:grid-cols-1" {
            @for (k, label, blurb, color, square) in KINDS {
                @let xs: Vec<&str> = skills.iter().filter(|s| s.kind == k).map(|s| s.name.as_str()).collect();
                div class="grid grid-cols-[20px_minmax(0,1fr)] gap-2.5 bg-l-p1 border border-l-ln rounded-[10px] px-4 py-3.5" {
                    i class={"w-3 h-3 mt-[7px] " (if square { "rounded-[2px]" } else { "rounded-full" })} style={"background:" (color)} {}
                    div {
                        b class="block font-semibold" { (label) " " span class="text-l-ink3 font-normal" { (xs.len()) } }
                        span class="text-[14.5px] text-l-ink2 leading-normal" { (blurb) }
                        small class="block font-mono text-[12.5px] text-l-ink3 mt-1.5" { (xs.iter().take(2).copied().collect::<Vec<_>>().join(" · ")) }
                    }
                }
            }
        }
    }
}

fn context_bar(snap: &Snapshot) -> Markup {
    let c = &snap.context;
    let (total, budget, count) = (c.total_tokens_est.get(), c.budget_tokens.get(), c.count);
    let max = super::model::num(total.max(budget).max(1));
    let pct = |v: u64| super::geom::n(100.0 * super::model::num(v) / max);
    html! {
        div class="relative flex gap-0.5 h-10 mt-[30px] mb-2" aria-label={"Always-on listing cost against the " (fmt(budget)) " token budget"} {
            div class="bg-[rgba(0,120,212,.32)] border border-acc rounded-l-[5px]" style={"width:" (pct(total)) "%"} {}
            div class="flex-1 border border-dashed border-l-ln rounded-r-[5px] bg-[repeating-linear-gradient(135deg,var(--color-l-p2)_0_2px,transparent_2px_8px)]" {}
            div class="absolute -top-2 -bottom-2 w-0.5 bg-warn" style={"left:" (pct(budget)) "%"} {
                span class="absolute bottom-[calc(100%+2px)] -right-0.5 font-mono font-medium text-xs text-warn whitespace-nowrap" { "budget " (fmt(budget)) }
            }
        }
        div class="flex justify-between gap-3 flex-wrap font-mono text-[12.5px] text-l-ink3 [&_b]:font-medium [&_b]:text-l-ink2" {
            span { b { (fmt(total)) } " tok from " (count) " always-on descriptions" }
            span { b { (format!("{:.1}", super::model::ratio(total, budget))) "×" } " the budget" }
        }
    }
}

fn schema() -> Markup {
    // Spacing inside <pre> is significant: every literal below is exact.
    let k = |s: &str| html! { span class="text-[#9cdcfe]" { "\"" (s) "\"" } };
    let s = |s: &str| html! { span class="text-[#ce9178]" { "\"" (s) "\"" } };
    let n = |s: &str| html! { span class="text-[#b5cea8]" { (s) } };
    let ev = |dt: &str,
              pad: &str,
              ty: &str,
              typad: &str,
              node: &str,
              file: Option<(&str, &str)>,
              last: bool| {
        html! {
            "    { " (k("dt")) ": " (n(dt)) "," (pad) " " (k("type")) ": " (s(ty)) "," (typad) " " (k("node")) ": " (s(node))
            @if let Some((npad, f)) = file { "," (npad) " " (k("file")) ": " (s(f)) }
            " }" (if last { "\n" } else { ",\n" })
        }
    };
    html! {
        pre class="m-0 px-[18px] py-4 font-mono text-[13px] leading-[1.65] text-[#d4d4d4] overflow-x-auto" {
            span class="text-[#6a9955]" { "// one session rebuilt from its transcript, dt = seconds since start" } "\n"
            "{ " (k("id")) ": " (s("b71d04aa")) ", " (k("host")) ": " (s("laptop")) ", " (k("task")) ": " (s("review this release before I ship it")) ",\n"
            "  " (k("events")) ": [\n"
            (ev("5", " ", "invoke", "", "release-review", None, false))
            (ev("12", "", "read", "  ", "release-review", Some(("   ", "SKILL.md")), false))
            (ev("31", "", "ref", "   ", "release-review", Some(("   ", "checklist.md")), false))
            (ev("58", "", "read", "  ", "migration-gotchas", Some(("", "SKILL.md")), true))
            "  ] }"
        }
    }
}

/// The landing page. `demo` is the demo's path (with trailing slash),
/// `assets` the static prefix, `snap` the demo's data.
#[must_use]
pub fn page(demo: &str, assets: &str, snap: &Snapshot) -> Markup {
    html! {
        (DOCTYPE)
        html lang="en" class="scroll-pt-[76px]" {
            head {
                meta charset="utf-8";
                meta name="viewport" content="width=device-width,initial-scale=1";
                title { "skills-view" }
                meta name="description" content="skills-view: an open-source map of a Claude Code skills folder. What is a skill, what is knowledge, what it costs in context, and how agents actually walk it. With a live demo.";
                link rel="icon" type="image/svg+xml" href=(FAVICON);
                link rel="preconnect" href="https://fonts.googleapis.com";
                link rel="stylesheet" href=(FONTS);
                link rel="stylesheet" href={(assets) "/app.css"};
            }
            body class="m-0 bg-l-bg text-l-ink font-body text-[17px] leading-[1.7] overflow-x-clip antialiased [&_:focus-visible]:outline-acc2 [&_:focus-visible]:outline-offset-2" {
                (nav(demo))
                (header(demo))
                (demo_frame(demo))
                (article(demo, snap))
                (footer())
            }
        }
    }
}

fn nav(demo: &str) -> Markup {
    html! {
        nav class="sticky top-0 z-10 bg-[rgba(17,18,20,.86)] backdrop-blur-[10px] border-b border-l-ln2" aria-label="Main" {
            div class={(WIDE) " flex items-center gap-[18px] min-h-[58px]"} {
                a class="flex items-center gap-2.5 font-mono font-semibold text-[15.5px] text-l-ink no-underline whitespace-nowrap" href="#top" { (logo(26)) "skills-view" }
                div class="ml-auto flex gap-0.5 flex-wrap" {
                    a href="#why" class=(NAV_LINK) { "Why" }
                    a href="#kinds" class=(NAV_LINK) { "Kinds" }
                    a href="#traces" class=(NAV_LINK) { "Traces" }
                    a href="#run" class=(NAV_LINK) { "Run it" }
                    a href=(REPO) class=(NAV_LINK) { "Source" }
                    a href=(demo) class=(NAV_CTA) { "Open the demo" }
                }
            }
        }
    }
}

fn header(demo: &str) -> Markup {
    html! {
        header id="top" class="pt-[clamp(44px,7vw,88px)] pb-[30px]" {
            div class=(COL) {
                div class="flex flex-wrap gap-2 mb-[18px] [&>span]:text-[13px] [&>span]:font-medium [&>span]:border [&>span]:rounded-full [&>span]:px-[11px] [&>span]:py-[3px]" {
                    span class="text-acc2 border-[rgba(77,170,252,.4)]" { "Open source" }
                    span class="text-l-ink2 border-l-ln" { "Claude Code" }
                    span class="text-l-ink2 border-l-ln" { "Side project" }
                }
                h1 class="font-display font-bold text-[clamp(36px,5.4vw,58px)] leading-[1.05] tracking-[-0.03em] mt-0 mb-[18px] [text-wrap:balance]" { "skills-view: seeing what my agents actually know" }
                p class="text-[clamp(18px,1.8vw,20.5px)] leading-[1.55] text-l-ink2 mt-0 mb-6" {
                    "My Claude Code setup grew to over a hundred skills, and I had no idea which ones the agent used, what they cost in context, or which traps it walked into. So I built a map of the whole thing."
                }
                div class="flex items-center gap-3 text-[14.5px] text-l-ink3" {
                    span class="w-9 h-9 rounded-full bg-[linear-gradient(135deg,#0078d4,#3fae96)] grid place-items-center font-semibold text-sm text-white flex-none" aria-hidden="true" { "N" }
                    span { b class="text-l-ink font-medium" { "Nils" } " · " a class=(LINK) href="https://ilmal.se" { "ilmal.se" } " · December 2026 · 6 min read" }
                }
                div class="flex flex-wrap gap-2.5 mt-[26px]" {
                    a class=(BTN_PRI) href=(demo) { "Open the live demo" }
                    a class=(BTN) href=(REPO) { "View the source" }
                    a class=(BTN) href="#why" { "Read the write-up" }
                }
            }
        }
    }
}

fn demo_frame(demo: &str) -> Markup {
    let view = |v: &str| format!("{demo}{v}");
    html! {
        section class={(WIDE) " mt-[18px] mx-auto"} aria-label="Live demo" {
            div class="border border-[#33373f] rounded-xl overflow-hidden bg-[#1f1f1f] shadow-[0_30px_90px_rgba(0,0,0,.5)] max-[700px]:hidden" {
                div class="flex items-center gap-3 h-[38px] px-3 bg-[#181818] border-b border-[#2b2b2b] font-mono text-[12.5px] text-[#9d9d9d]" {
                    i class="w-2.5 h-2.5 rounded-full bg-[#3c3c3c] inline-block" {}
                    i class="w-2.5 h-2.5 rounded-full bg-[#3c3c3c] inline-block" {}
                    i class="w-2.5 h-2.5 rounded-full bg-[#3c3c3c] inline-block" {}
                    span class="flex-1 text-center whitespace-nowrap truncate max-[640px]:hidden" { "skills-view.ilmal.se/demo" }
                    a class="font-body font-medium text-[12.5px] no-underline whitespace-nowrap text-acc2 hover:text-[#7cc2ff]" href=(demo) target="_top" { "Open full screen ↗" }
                }
                iframe name="demo" src=(view("map")) title="skills-view live demo" loading="lazy"
                  class="block w-full h-[min(680px,78vh)] min-h-[460px] border-0 bg-[#1f1f1f] max-[640px]:h-[72vh]" {}
            }
            a class="hidden max-[700px]:grid grid-cols-[40px_minmax(0,1fr)_auto] gap-3.5 items-center bg-l-p1 border border-l-ln rounded-xl p-4 no-underline text-l-ink2 text-[14.5px] leading-[1.45]" href=(demo) {
                (logo(40))
                span { b class="block text-l-ink text-base mb-0.5" { "Open the live demo" } "The real app on an imaginary library. Pinch the map, tap a node, replay a trace." }
                em class="not-italic text-acc2 text-xl" { "→" }
            }
            p class="text-sm text-l-ink3 mt-3 mb-0 text-center max-[700px]:hidden" { "This is the real app, running on an imaginary shop's skills library. Drag the map, click a node, replay a trace." }
            div class="flex flex-wrap justify-center gap-1.5 mt-3 max-[700px]:hidden" role="group" aria-label="Jump to a view in the demo" {
                @for (v, label) in [("map", "Map"), ("traces", "Traces"), ("context", "Context"), ("inventory", "Inventory")] {
                    a class=(TAB) href=(view(v)) target="demo" { (label) }
                }
            }
        }
    }
}

fn article(demo: &str, snap: &Snapshot) -> Markup {
    let view = |v: &str| format!("{demo}{v}");
    html! {
        article class="pt-[clamp(48px,6vw,80px)] pb-5" {
            div class={(COL) " [&_ul]:mt-0 [&_ul]:mb-5 [&_ul]:pl-[22px] [&_ul]:list-disc [&_li]:my-1.5 [&_li]:marker:text-l-ink3"} {
                h2 id="why" class=(H2) { "Why I built it" }
                p class=(P) { "I run Claude Code against a few repos every day, and over a year I kept writing things down for it: how our servers are laid out, what a known bug looks like in the database, which lint rules will fail a build, what never to touch in production. Each note became a \"skill\" in " (code("~/.claude/skills")) "." }
                p class=(P) { "After a while I couldn't answer simple questions about that folder. Which of these does the agent actually open? How much of every session goes to just listing them? When it fixes a ticket, does it find the right note, or does it wander? I was writing knowledge for a reader I couldn't watch." }
                p class=(P) { "skills-view is my answer: a static page that reads a snapshot of the folder and shows it as something you can explore, plus a log of how agents really moved through it." }

                h2 id="kinds" class=(H2) { "Most of my \"skills\" aren't skills" }
                p class=(P) { "The first thing the map made obvious: only a handful of entries are tasks I ask Claude to run, like a PR review or an incident write-up. Everything else is knowledge. It is there so the agent knows how a system works, how I like a kind of work done, or which trap not to step in. Treating both the same was confusing for me and, I suspect, for the model." }
                figure class="my-[30px] mx-0" {
                    (kinds_grid(snap))
                    figcaption class=(FIGCAP) { "Each entry declares its kind in its " (code("SKILL.md")) " frontmatter. Skills are squares on the map, knowledge is circles. Counts and examples come from the demo library." }
                }
                p class=(P) { "The view never guesses. An entry without a " (code("kind:")) " field shows up as unclassified, which turned out to be a useful to-do list." }
                p class=(SEE) { a class=(LINK) href=(view("map")) { "See the map in the demo" } }

                h2 id="context" class=(H2) { "The context bill nobody shows you" }
                p class=(P) { "Claude Code loads the name and description of every always-on skill into every session, before you have typed anything. That listing has a budget of about 1% of the context window. Go over it and the descriptions of the least-used skills are silently dropped." }
                figure class="my-[30px] mx-0 bg-l-p1 border border-l-ln rounded-[10px] p-[18px]" {
                    (context_bar(snap))
                    figcaption class=(FIGCAP) { "The demo library fits comfortably. Mine did not: it was several times over, and I only found out by drawing this bar." }
                }
                p class=(P) { "Not everything has to be always-on. Entries in the library tier cost nothing until a step reads them, so reference material can live there. The Context view ranks every always-on description by cost, marks the ones that would be dropped first, and flags long descriptions and bodies past the 500-line rule." }
                p class=(SEE) { a class=(LINK) href=(view("context")) { "See the context view in the demo" } }

                h2 id="traces" class=(H2) { "Watching the agent walk the tree" }
                p class=(P) { "The part I was most curious about. Every Claude Code session leaves a transcript, so I rebuild each one into a trace: every Skill tool call and every read of a file in the skills folder, in order, subagents included. Nothing is guessed. If the transcript doesn't prove it, it isn't in the trace." }
                figure class="my-[30px] mx-0 border border-l-ln rounded-[10px] overflow-hidden bg-[#15161a]" {
                    div class="flex justify-between items-center min-h-[45px] px-3.5 py-1.5 bg-l-p1 border-b border-l-ln font-mono text-[12.5px] text-l-ink3" { span { "trace.json" } }
                    (schema())
                }
                p class=(P) { "skills-view replays each session on the tree, step by step, next to the real size of the context at every model call, measured at the gateway. You can watch the context grow as each skill is read, and see which reads were worth it. Across sessions it adds up the patterns: where agents land first, what they read most, and which knowledge nobody ever reaches." }
                p class=(SEE) { a class=(LINK) href=(view("traces")) { "Replay the demo sessions" } }

                h2 id="learned" class=(H2) { "What it changed for me" }
                ul {
                    li { "I write shorter descriptions. The description is paid for in every session; the body only when it is used." }
                    li { "Depth goes into " (code("references/")) " files that a step loads when it needs them, not into one long body." }
                    li { "Every entry says what kind it is, and reference material moves to the library tier." }
                    li { "When a trace shows the agent reading the wrong runbook first, I look at the description that pulled it there." }
                }
                blockquote class="my-[26px] mx-0 py-1 pl-[18px] border-l-[3px] border-acc text-l-ink text-[19px] leading-[1.55]" { "The folder is a knowledge base for a reader I can't see. skills-view is how I watch that reader." }

                div id="run" class="border-t border-l-ln2 mt-14 pt-10 pb-2.5" {
                    h2 class=(H2) { "Run it on your own folder" }
                    ol class="list-none p-0 mt-0 mb-5 [counter-reset:s]" {
                        @for (b, rest) in [
                            ("Point it at your folder.", html! { " A small server reads " (code("~/.claude/skills")) ": every " (code("SKILL.md")) ", its references, links and listing cost, and serves them to the page." }),
                            ("Tag each entry", html! { " with a " (code("kind:")) " in its frontmatter: skill, runbook, gotcha, guide, map or reference." }),
                            ("Add transcripts", html! { " and the traces fill in. A showcase filter (press " (code("B")) ") hides private entries when you want to show it to someone." }),
                        ] {
                            li class="relative pl-11 my-3.5 [counter-increment:s] before:content-[counter(s)] before:absolute before:left-0 before:top-px before:w-7 before:h-7 before:rounded-full before:bg-accs before:text-white before:font-mono before:font-semibold before:text-[13px] before:leading-7 before:text-center" {
                                span { b { (b) } (rest) }
                            }
                        }
                    }
                    p class=(P) { "The code is open source. Find it at " a class=(LINK) href=(REPO) { "the repository" } "." }
                    div class="flex flex-wrap gap-2.5 mt-[26px]" {
                        a class=(BTN_PRI) href=(demo) { "Open the live demo" }
                        a class=(BTN) href=(REPO) { "View the source" }
                    }
                }
            }
        }
    }
}

fn footer() -> Markup {
    html! {
        footer class="border-t border-l-ln2 mt-[60px] pt-6 pb-9 text-sm text-l-ink3" {
            div class={(WIDE) " flex flex-wrap gap-x-[22px] gap-y-2 items-center"} {
                a class="font-mono font-semibold text-sm text-l-ink no-underline" href="#top" { "skills-view" }
                span { "by Nils · " a class="text-l-ink2" href="https://ilmal.se" { "ilmal.se" } " · " a class="text-l-ink2" href="https://github.com/ilmal" { "github.com/ilmal" } }
                span { "The demo uses an imaginary library; nothing in it is real data." }
            }
        }
    }
}
