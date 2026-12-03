//! skills-view-demo: the public site. The landing page at `/` and the
//! workspace on a fixed, embedded demo snapshot at `/demo`.
//!
//! This binary has no code path that reads the environment's skills repo,
//! usage log, transcripts or gateway log: the only data it can serve is the
//! snapshot compiled into it. Environment: `WEB_DIR` (built assets), `BIND`.

use std::process::ExitCode;
use std::sync::Arc;

use axum::Router;
use axum::http::{HeaderName, HeaderValue, header};
use axum::response::{Html, Redirect};
use axum::routing::get;
use skills_view::view::landing;
use skills_view::view::model::Source;
use skills_view::view::routes::{CSP, workspace};
use skills_view::view::source::Demo;
use tower_http::services::ServeDir;
use tower_http::set_header::SetResponseHeaderLayer;

const DEMO: &str = include_str!("../../../web/demo/demo-data.json");

fn header_layer(name: &'static str, value: &'static str) -> SetResponseHeaderLayer<HeaderValue> {
    SetResponseHeaderLayer::overriding(
        HeaderName::from_static(name),
        HeaderValue::from_static(value),
    )
}

#[tokio::main]
async fn main() -> ExitCode {
    let demo = match Demo::from_json(DEMO) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("demo data: {e}");
            return ExitCode::FAILURE;
        }
    };
    let web = std::env::var("WEB_DIR").unwrap_or_else(|_| "web/dist".to_owned());
    let bind = std::env::var("BIND").unwrap_or_else(|_| "0.0.0.0:8080".to_owned());
    let landing_html = landing::page("/demo/", "/assets", &demo.snapshot()).into_string();
    let src: Arc<dyn Source> = Arc::new(demo);
    let router = Router::new()
        .route(
            "/",
            get(move || async move {
                (
                    [(header::CACHE_CONTROL, "public, max-age=300")],
                    Html(landing_html),
                )
            }),
        )
        .route("/healthz", get(|| async { "ok" }))
        // A nested router answers `/demo` but not `/demo/`, which links use.
        .route("/demo/", get(|| async { Redirect::permanent("/demo") }))
        .nest("/demo", workspace(src, "/demo", "/assets"))
        .nest_service("/assets", ServeDir::new(&web))
        .layer(header_layer("x-content-type-options", "nosniff"))
        .layer(header_layer(
            "referrer-policy",
            "strict-origin-when-cross-origin",
        ))
        .layer(header_layer("x-frame-options", "SAMEORIGIN"))
        .layer(header_layer("content-security-policy", CSP));
    let listener = match tokio::net::TcpListener::bind(&bind).await {
        Ok(l) => l,
        Err(e) => {
            eprintln!("bind {bind}: {e}");
            return ExitCode::FAILURE;
        }
    };
    println!("skills-view demo listening on {bind}");
    let shutdown = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    match axum::serve(listener, router)
        .with_graceful_shutdown(shutdown)
        .await
    {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("serve: {e}");
            ExitCode::FAILURE
        }
    }
}
