//! The type contract: every type that crosses a boundary (HTTP responses,
//! MCP tool inputs and outputs), as one JSON Schema document generated from
//! the Rust types. The browser's TypeScript types and runtime validators are
//! generated from this, so Rust is the single source of truth.

use schemars::generate::SchemaSettings;
use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde_json::{Map, Value};

use crate::api::{Context, Meta, Skills, TraceDetail, Traces, Usage};
use crate::library::SessionSummary;
use crate::session::{CallDetail, Session};

/// Every named root type, in output order.
fn roots(g: &mut SchemaGenerator) -> Vec<(&'static str, Schema)> {
    fn add<T: JsonSchema>(
        g: &mut SchemaGenerator,
        out: &mut Vec<(&'static str, Schema)>,
        name: &'static str,
    ) {
        out.push((name, g.subschema_for::<T>()));
    }
    let mut out = Vec::new();
    add::<Meta>(g, &mut out, "Meta");
    add::<Skills>(g, &mut out, "Skills");
    add::<Context>(g, &mut out, "Context");
    add::<Usage>(g, &mut out, "Usage");
    add::<Traces>(g, &mut out, "Traces");
    add::<TraceDetail>(g, &mut out, "TraceDetail");
    add::<Vec<SessionSummary>>(g, &mut out, "SessionList");
    add::<Session>(g, &mut out, "Session");
    add::<CallDetail>(g, &mut out, "CallDetail");
    add::<String>(g, &mut out, "Text");
    add::<Vec<crate::analysis::model::Finding>>(g, &mut out, "Findings");
    add::<Vec<crate::analysis::model::Run>>(g, &mut out, "Runs");
    out
}

/// Close every object schema that lists its properties: an unknown field in
/// a response is drift and must fail validation, not pass silently.
fn close_objects(v: &mut Value) {
    match v {
        Value::Object(m) => {
            if m.contains_key("properties") && !m.contains_key("additionalProperties") {
                m.insert("additionalProperties".to_owned(), Value::Bool(false));
            }
            for x in m.values_mut() {
                close_objects(x);
            }
        }
        Value::Array(a) => a.iter_mut().for_each(close_objects),
        _ => {}
    }
}

/// The whole contract: `{ "$defs": {…}, "roots": { name: schema } }`.
/// Generated in serialize mode, so a field that is always sent is required.
#[must_use]
pub fn document() -> Value {
    let mut g = SchemaSettings::draft2020_12()
        .for_serialize()
        .into_generator();
    let roots = roots(&mut g);
    let defs: Map<String, Value> = g.take_definitions(true);
    let mut doc = serde_json::json!({
        "$defs": Value::Object(defs),
        "roots": Value::Object(roots.into_iter().map(|(n, s)| (n.to_owned(), s.to_value())).collect()),
    });
    close_objects(&mut doc);
    doc
}
