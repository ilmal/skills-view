//! The server-rendered workspace. Rust derives everything (layouts, highlight
//! sets, charts, formatting) and renders typed HTML with `maud`, which escapes
//! all data. The browser script only moves the map camera, shows tooltips,
//! plays traces, and swaps regions after navigation.

// Drawing code reads best with short coordinate names, the URL state is a
// bag of independent toggles, and long `html!` bodies are flat markup.
#![allow(
    clippy::many_single_char_names,
    clippy::struct_excessive_bools,
    clippy::too_many_lines
)]

pub mod geom;
pub mod landing;
pub mod map;
pub mod model;
pub mod navigator;
pub mod parts;
pub mod rich;
pub mod routes;
pub mod shell;
pub mod source;
pub mod tables;
pub mod traces;
pub mod ui;

use maud::Markup;

use model::{Model, Source};
use ui::{Ui, View};

/// What every renderer needs.
pub struct Cx<'a> {
    /// The derived workspace.
    pub m: &'a Model,
    /// The URL state.
    pub ui: &'a Ui,
    /// Path prefix of the app (`""` or `/demo`).
    pub base: &'a str,
    /// Path prefix of the static assets.
    pub assets: &'a str,
}

/// Render one page of the workspace.
#[must_use]
pub fn render(src: &dyn Source, ui: &Ui, base: &str, assets: &str) -> Markup {
    let m = Model::new(src.snapshot(), ui.baby, src.live());
    let cx = Cx {
        m: &m,
        ui,
        base,
        assets,
    };
    let (title, body) = match ui.view {
        View::Map => ("Map", map::view(&cx)),
        View::Traces => {
            let detail = m.trace(ui.trace.as_ref()).and_then(|(_, t)| {
                src.detail(&t.id, ui.sub.as_deref()).map(|mut d| {
                    // The model already hid the prompt in baby mode; keep the detail consistent.
                    if ui.sub.is_none() {
                        d.task.clone_from(&t.task);
                    }
                    d
                })
            });
            ("Traces", traces::view(&cx, detail.as_ref()))
        }
        View::Context => ("Context", tables::context(&cx)),
        View::Inventory => ("Inventory", tables::inventory(&cx)),
        View::Navigator => ("Navigator", navigator::view(&cx)),
    };
    shell::page(&cx, title, &body)
}
