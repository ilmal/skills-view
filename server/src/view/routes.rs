//! The workspace's HTTP routes, shared by the live server and the demo.
//! Every page is a GET of a URL; the client script only makes it smoother.

use std::collections::HashMap;
use std::sync::Arc;

use axum::Router;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::routing::get;

use super::model::Source;
use super::ui::{Ui, View};

struct App {
    src: Arc<dyn Source>,
    base: &'static str,
    assets: &'static str,
}

const BABY_COOKIE: &str = "skills_baby";

fn baby(h: &HeaderMap) -> bool {
    let off = h
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .any(|c| c.trim() == format!("{BABY_COOKIE}=off"));
    !off
}

async fn page(app: Arc<App>, view: View, q: HashMap<String, String>, h: HeaderMap) -> Response {
    let ui = Ui::parse(view, &q, baby(&h));
    let a = Arc::clone(&app);
    match tokio::task::spawn_blocking(move || {
        super::render(a.src.as_ref(), &ui, a.base, a.assets).into_string()
    })
    .await
    {
        Ok(html) => ([(header::CACHE_CONTROL, "no-store")], Html(html)).into_response(),
        Err(_) => (StatusCode::INTERNAL_SERVER_ERROR, "render failed").into_response(),
    }
}

async fn root(
    State(app): State<Arc<App>>,
    Query(q): Query<HashMap<String, String>>,
    h: HeaderMap,
) -> Response {
    page(app, View::Map, q, h).await
}

async fn view(
    State(app): State<Arc<App>>,
    Path(slug): Path<String>,
    Query(q): Query<HashMap<String, String>>,
    h: HeaderMap,
) -> Response {
    match View::from_slug(&slug) {
        Some(v) => page(app, v, q, h).await,
        None => (StatusCode::NOT_FOUND, "not found").into_response(),
    }
}

/// Only same-app relative paths; never `//host` or a scheme.
fn safe_back(base: &str, back: Option<&String>) -> String {
    back.filter(|b| {
        b.starts_with('/') && !b.starts_with("//") && !b.contains('\\') && b.starts_with(base)
    })
    .cloned()
    .unwrap_or_else(|| format!("{base}/"))
}

async fn set_baby(
    State(app): State<Arc<App>>,
    Query(q): Query<HashMap<String, String>>,
) -> Response {
    let on = q.get("to").map(String::as_str) != Some("off");
    let path = if app.base.is_empty() { "/" } else { app.base };
    let cookie = if on {
        format!("{BABY_COOKIE}=on; Path={path}; Max-Age=0; SameSite=Lax")
    } else {
        format!("{BABY_COOKIE}=off; Path={path}; Max-Age=31536000; SameSite=Lax")
    };
    let mut r = Redirect::to(&safe_back(app.base, q.get("back"))).into_response();
    if let Ok(v) = HeaderValue::from_str(&cookie) {
        r.headers_mut().insert(header::SET_COOKIE, v);
    }
    r
}

/// Content-Security-Policy for every page: scripts only from this origin
/// (there are no inline scripts), styles from here plus inline `style`
/// attributes and Google Fonts for the landing page.
pub const CSP: &str = "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline' https://fonts.googleapis.com; font-src 'self' https://fonts.gstatic.com; img-src 'self' data:; frame-src 'self'; frame-ancestors 'self'; base-uri 'none'; form-action 'self'; object-src 'none'";

/// The workspace routes. `base` is where the router is mounted (`""` or
/// `/demo`); `assets` is where `app.css` and `app.js` are served.
pub fn workspace(src: Arc<dyn Source>, base: &'static str, assets: &'static str) -> Router {
    Router::new()
        .route("/", get(root))
        .route("/baby", get(set_baby))
        .route("/{view}", get(view))
        .with_state(Arc::new(App { src, base, assets }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn back_links_stay_inside_the_app() {
        assert_eq!(
            safe_back("/demo", Some(&"/demo/map?sel=x".to_owned())),
            "/demo/map?sel=x"
        );
        assert_eq!(
            safe_back("/demo", Some(&"//evil.example".to_owned())),
            "/demo/"
        );
        assert_eq!(
            safe_back("/demo", Some(&"https://evil.example".to_owned())),
            "/demo/"
        );
        assert_eq!(safe_back("", Some(&"/\\evil".to_owned())), "/");
    }
}
