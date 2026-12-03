//! Every view renders for the demo snapshot under a spread of URL states,
//! and the output carries what each view promises.

#![allow(clippy::panic)] // a test fails by panicking

use std::collections::HashMap;

use skills_view::view::model::Source;
use skills_view::view::source::Demo;
use skills_view::view::ui::{Ui, View};
use skills_view::view::{landing, render};

const DEMO: &str = include_str!("../../web/demo/demo-data.json");

fn demo() -> Demo {
    Demo::from_json(DEMO).unwrap_or_else(|e| panic!("demo json: {e}"))
}

fn page(src: &dyn Source, view: View, pairs: &[(&str, &str)], baby: bool) -> String {
    let q: HashMap<String, String> = pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect();
    render(src, &Ui::parse(view, &q, baby), "/demo", "/assets").into_string()
}

#[test]
fn every_view_renders_in_both_modes() {
    let d = demo();
    for view in View::ALL {
        for baby in [true, false] {
            let html = page(&d, view, &[], baby);
            assert!(html.starts_with("<!DOCTYPE html>"), "{view:?} baby={baby}");
            for region in [
                "id=\"tabs\"",
                "id=\"ex\"",
                "id=\"ed\"",
                "id=\"ins\"",
                "id=\"sb\"",
            ] {
                assert!(html.contains(region), "{view:?} baby={baby} lacks {region}");
            }
        }
    }
}

#[test]
fn map_states_render() {
    let d = demo();
    let snap = d.snapshot();
    let first = snap
        .skills
        .skills
        .first()
        .map_or_else(String::new, |s| s.name.to_string());
    let cases: Vec<Vec<(&str, &str)>> = vec![
        vec![("layout", "radial")],
        vec![
            ("group", "kind"),
            ("links", "0"),
            ("refs", "1"),
            ("heat", "1"),
        ],
        vec![("sel", first.as_str())],
        vec![("q", "test"), ("hide", "reference")],
        vec![
            ("sel", "no-such-skill"),
            ("layout", "bogus"),
            ("q", "<script>"),
        ],
    ];
    for c in &cases {
        let html = page(&d, View::Map, c, false);
        assert!(html.contains("id=\"msvg\""), "{c:?}");
        assert!(
            !html.contains("<script>alert") && !html.contains("value=\"<script>"),
            "{c:?} unescaped"
        );
    }
    let sel = page(&d, View::Map, &[("sel", first.as_str())], false);
    assert!(sel.contains(&format!("data-n=\"{first}\"")));
}

#[test]
fn trace_playback_steps_render() {
    let d = demo();
    let snap = d.snapshot();
    let Some(t) = snap.traces.traces.first() else {
        return;
    };
    let id = t.id.to_string();
    for step in ["0", "1", "3", "9999", "x"] {
        let html = page(
            &d,
            View::Traces,
            &[("trace", id.as_str()), ("step", step)],
            false,
        );
        assert!(html.contains("id=\"replay\""), "step {step}");
    }
}

#[test]
fn inventory_sorts_render() {
    let d = demo();
    for sort in ["name", "kind", "tok", "lines", "uses", "junk"] {
        for dir in ["asc", "desc"] {
            let html = page(&d, View::Inventory, &[("sort", sort), ("dir", dir)], false);
            assert!(html.contains("data-href"), "{sort} {dir}");
        }
    }
}

#[test]
fn landing_renders_from_passed_snapshot() {
    let html = landing::page("/demo/", "/assets", &demo().snapshot()).into_string();
    assert!(html.contains("href=\"/demo/\""));
    assert!(html.contains("github.com/ilmal/skills-view"));
}
