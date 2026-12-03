//! skills-view-server: the private workspace on live data, plus its JSON API.
//!
//! Environment: `SKILLS_REPO` (required), `SKILLS_DATA`, `CC_PROJECTS`,
//! `CCR_LOG_DIR`, `TRACE_HOST`, `WEB_DIR`, `BIND`. See `config.rs`.

use std::collections::HashMap;
use std::sync::Arc;

use axum::extract::{Query, State};
use axum::http::{HeaderName, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use serde::Serialize;
use skills_view::catalog;
use skills_view::config::Config;
use skills_view::transcripts::{self, Cache};
use skills_view::types::ShortSessionId;
use skills_view::view::model::Source;
use skills_view::view::routes::{CSP, workspace};
use skills_view::view::source::Live;
use tower_http::services::ServeDir;
use tower_http::set_header::SetResponseHeaderLayer;

type App = Live;
type Shared = State<Arc<App>>;

const DEFAULT_TRACES: usize = 80;
const MAX_TRACES: usize = 300;

fn fail(status: StatusCode, msg: &str) -> Response {
    (status, msg.to_owned()).into_response()
}

/// Run blocking file I/O off the async workers and return JSON, never cached.
async fn json<T, F>(app: Arc<App>, f: F) -> Response
where
    T: Serialize + Send + 'static,
    F: FnOnce(&App) -> Option<T> + Send + 'static,
{
    match tokio::task::spawn_blocking(move || f(&app)).await {
        Ok(Some(body)) => ([(header::CACHE_CONTROL, "no-store")], Json(body)).into_response(),
        Ok(None) => fail(StatusCode::NOT_FOUND, "no transcript for that session id"),
        Err(_) => fail(StatusCode::INTERNAL_SERVER_ERROR, "internal error"),
    }
}

async fn meta(State(a): Shared) -> Response {
    json(a, |a| Some(catalog::meta(&a.cfg))).await
}

async fn skills(State(a): Shared) -> Response {
    json(a, |a| Some(catalog::skills(&a.cfg))).await
}

async fn context(State(a): Shared) -> Response {
    json(a, |a| Some(catalog::context(&a.cfg))).await
}

async fn usage(State(a): Shared) -> Response {
    json(a, |a| Some(catalog::usage(&a.cfg))).await
}

async fn traces(State(a): Shared, Query(q): Query<HashMap<String, String>>) -> Response {
    let limit = match q.get("limit").map(|l| l.parse::<usize>()) {
        None => DEFAULT_TRACES,
        Some(Ok(n)) if (1..=MAX_TRACES).contains(&n) => n,
        Some(_) => return fail(StatusCode::BAD_REQUEST, "limit must be 1..300"),
    };
    json(a, move |a| {
        Some(transcripts::traces(&a.cfg, &a.cache, limit))
    })
    .await
}

async fn trace_detail(State(a): Shared, Query(q): Query<HashMap<String, String>>) -> Response {
    let Some(id) = q
        .get("id")
        .and_then(|i| ShortSessionId::parse(i.as_str()).ok())
    else {
        return fail(StatusCode::BAD_REQUEST, "id must be 8 hex characters");
    };
    json(a, move |a| transcripts::trace_detail(&a.cfg, &a.cache, &id, None)).await
}

fn header_layer(name: &'static str, value: &'static str) -> SetResponseHeaderLayer<HeaderValue> {
    SetResponseHeaderLayer::overriding(
        HeaderName::from_static(name),
        HeaderValue::from_static(value),
    )
}

#[tokio::main]
async fn main() -> std::process::ExitCode {
    let cfg = match Config::from_env() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("config: {e}");
            return std::process::ExitCode::FAILURE;
        }
    };
    let bind = cfg.bind;
    let web = cfg.web_dir.clone();
    let app = Arc::new(Live {
        cfg,
        cache: Cache::default(),
    });

    // Warm the transcript cache so the first Traces view does not wait on a cold scan.
    let warm = Arc::clone(&app);
    tokio::task::spawn_blocking(move || {
        let _ = transcripts::traces(&warm.cfg, &warm.cache, DEFAULT_TRACES);
    });

    let src: Arc<dyn Source> = app.clone();
    let router = Router::new()
        .route("/healthz", get(|| async { "ok" }))
        .route("/api/meta", get(meta))
        .route("/api/skills", get(skills))
        .route("/api/context", get(context))
        .route("/api/usage", get(usage))
        .route("/api/traces", get(traces))
        .route("/api/trace-detail", get(trace_detail))
        .with_state(Arc::clone(&app))
        .merge(workspace(src, "", "/assets"))
        .nest_service("/assets", ServeDir::new(&web))
        .layer(header_layer("x-content-type-options", "nosniff"))
        .layer(header_layer(
            "referrer-policy",
            "strict-origin-when-cross-origin",
        ))
        .layer(header_layer("x-frame-options", "SAMEORIGIN"))
        .layer(header_layer("content-security-policy", CSP));

    let listener = match tokio::net::TcpListener::bind(bind).await {
        Ok(l) => l,
        Err(e) => {
            eprintln!("bind {bind}: {e}");
            return std::process::ExitCode::FAILURE;
        }
    };
    println!("skills-view listening on {bind}");
    let shutdown = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    match axum::serve(listener, router)
        .with_graceful_shutdown(shutdown)
        .await
    {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("serve: {e}");
            std::process::ExitCode::FAILURE
        }
    }
}
