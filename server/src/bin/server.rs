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
use skills_view::library::Library;
use skills_view::session;
use skills_view::transcripts::{self, Cache};
use skills_view::types::CallId;
use skills_view::types::ShortSessionId;
use skills_view::view::model::Source;
use skills_view::view::routes::{CSP, workspace};
use skills_view::view::source::Live;
use tower_http::services::{ServeDir, ServeFile};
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
    json(a, move |a| {
        transcripts::trace_detail(&a.cfg, &a.cache, &id, None)
    })
    .await
}

/// Longest tool result text the API returns in one response.
const DETAIL_CHARS: usize = 400_000;

fn short_id(q: &HashMap<String, String>) -> Option<ShortSessionId> {
    q.get("id")
        .and_then(|i| ShortSessionId::parse(i.as_str()).ok())
}

async fn sessions(State(a): Shared, Query(q): Query<HashMap<String, String>>) -> Response {
    let limit = match q.get("limit").map(|l| l.parse::<usize>()) {
        None => DEFAULT_TRACES,
        Some(Ok(n)) if (1..=MAX_TRACES).contains(&n) => n,
        Some(_) => return fail(StatusCode::BAD_REQUEST, "limit must be 1..300"),
    };
    json(a, move |a| Some(a.lib.summaries(limit))).await
}

async fn findings(State(a): Shared, Query(q): Query<HashMap<String, String>>) -> Response {
    use skills_view::analysis::store::FindingFilter;
    let status = match q.get("status") {
        None => None,
        Some(v) => match serde_json::from_value(serde_json::Value::String(v.clone())) {
            Ok(s) => Some(s),
            Err(_) => return fail(StatusCode::BAD_REQUEST, "unknown status"),
        },
    };
    let trace = match q.get("trace") {
        None => None,
        Some(t) => match ShortSessionId::parse(t.clone()) {
            Ok(t) => Some(t),
            Err(_) => return fail(StatusCode::BAD_REQUEST, "trace must be 8 hex characters"),
        },
    };
    let filter = FindingFilter {
        status,
        trace,
        skill: None,
    };
    json(a, move |a| {
        Some(a.store.as_ref().map_or_default(|s| s.findings(&filter)))
    })
    .await
}

async fn runs(State(a): Shared, Query(q): Query<HashMap<String, String>>) -> Response {
    let limit = q
        .get("limit")
        .and_then(|l| l.parse::<usize>().ok())
        .unwrap_or(50)
        .clamp(1, 500);
    json(a, move |a| {
        Some(a.store.as_ref().map_or_default(|s| s.runs(limit)))
    })
    .await
}

async fn session_full(State(a): Shared, Query(q): Query<HashMap<String, String>>) -> Response {
    let Some(id) = short_id(&q) else {
        return fail(StatusCode::BAD_REQUEST, "id must be 8 hex characters");
    };
    let agent = q.get("agent").cloned();
    json(a, move |a| match agent {
        Some(ag) => a.lib.subagent(&id, &ag).map(|s| (*s).clone()),
        None => a.lib.session(&id).map(|s| (*s).clone()),
    })
    .await
}

async fn call(State(a): Shared, Query(q): Query<HashMap<String, String>>) -> Response {
    let (Some(id), Some(cid)) = (
        short_id(&q),
        q.get("call").and_then(|c| CallId::parse(c.as_str()).ok()),
    ) else {
        return fail(StatusCode::BAD_REQUEST, "id and call are required");
    };
    let agent = q.get("agent").cloned();
    json(a, move |a| {
        let s = match agent {
            Some(ag) => a.lib.subagent(&id, &ag)?,
            None => a.lib.session(&id)?,
        };
        session::call_detail(&s, &cid, DETAIL_CHARS)
    })
    .await
}

async fn injection(State(a): Shared, Query(q): Query<HashMap<String, String>>) -> Response {
    let (Some(id), Some(idx)) = (
        short_id(&q),
        q.get("idx").and_then(|i| i.parse::<usize>().ok()),
    ) else {
        return fail(StatusCode::BAD_REQUEST, "id and idx are required");
    };
    json(a, move |a| {
        session::injection_text(&*a.lib.session(&id)?, idx, DETAIL_CHARS)
    })
    .await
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
    let lib = Library::new(
        cfg.cc_projects.clone(),
        cfg.repo.clone(),
        cfg.gateway_db.clone(),
    );
    let store = skills_view::analysis::store::Store::open(
        &cfg.analysis_repo,
        skills_view::analysis::store::Committer::default(),
    )
    .ok();
    let app = Arc::new(Live {
        cfg,
        cache: Cache::default(),
        lib,
        store,
    });

    // Warm the transcript cache so the first Traces view does not wait on a cold scan.
    let warm = Arc::clone(&app);
    tokio::task::spawn_blocking(move || {
        let _ = transcripts::traces(&warm.cfg, &warm.cache, DEFAULT_TRACES);
        // And the session summaries (transcript parse + one router-log scan).
        let _ = warm.lib.summaries(DEFAULT_TRACES);
    });

    let src: Arc<dyn Source> = app.clone();
    // The JSON API answers at `/api/…` (maud pages, the public site) and at
    // `/app/api/…`, because the Solid app at `/app/` fetches relative URLs.
    let api = Router::new()
        .route("/api/meta", get(meta))
        .route("/api/skills", get(skills))
        .route("/api/context", get(context))
        .route("/api/usage", get(usage))
        .route("/api/traces", get(traces))
        .route("/api/trace-detail", get(trace_detail))
        .route("/api/v2/sessions", get(sessions))
        .route("/api/v2/session", get(session_full))
        .route("/api/v2/call", get(call))
        .route("/api/v2/injection", get(injection))
        .route("/api/v2/findings", get(findings))
        .route("/api/v2/runs", get(runs))
        .with_state(Arc::clone(&app));
    let router = Router::new()
        .route("/healthz", get(|| async { "ok" }))
        .merge(api.clone())
        .nest("/app", api)
        .route(
            "/app",
            get(|| async { axum::response::Redirect::permanent("/app/") }),
        )
        .route_service("/app/", ServeFile::new(web.join("index.html")))
        .nest_service("/app/assets", ServeDir::new(web.join("assets")))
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
