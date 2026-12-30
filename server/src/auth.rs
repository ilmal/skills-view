//! Fail-closed HTTP auth for the skills-view server.
//!
//! One pre-shared token guards the whole server (API + workspace pages). Scripts
//! and the MCP callers present `Authorization: Bearer <token>`; a browser logs in
//! once at `POST /login` and carries an `sv_auth` cookie. The token is never put
//! in a URL. A missing or empty `SKILLS_VIEW_AUTH_TOKEN` is a startup error.

use axum::Extension;
use axum::extract::Request;
use axum::http::{HeaderMap, Method, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

/// Cookie carrying the session value (HMAC of the token, not the token itself).
pub const COOKIE: &str = "sv_auth";
const COOKIE_MAX_AGE: u64 = 2_592_000;
/// Paths served without auth (health probe; the login form posts here).
pub const PUBLIC: [&str; 2] = ["/healthz", "/login"];

/// Read and validate the token from the environment. Fails closed.
pub fn token_from_env() -> Result<String, String> {
    let raw =
        std::env::var("SKILLS_VIEW_AUTH_TOKEN").map_err(|_| "SKILLS_VIEW_AUTH_TOKEN is not set".to_owned())?;
    let t = raw.trim().to_owned();
    if t.len() < 32 {
        return Err("SKILLS_VIEW_AUTH_TOKEN must be at least 32 characters".to_owned());
    }
    Ok(t)
}

/// Length-independent constant-time byte comparison.
fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    let n = a.len().max(b.len());
    let mut diff = a.len() ^ b.len();
    for i in 0..n {
        let x = a.get(i).copied().unwrap_or(0);
        let y = b.get(i).copied().unwrap_or(0);
        diff |= usize::from(x ^ y);
    }
    diff == 0
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        let _ = write!(s, "{b:02x}");
    }
    s
}

/// The session value stored in the cookie: sha256(token). It never equals the
/// token, so a leaked cookie/log does not reveal the bearer, but it is stable
/// across restarts (derived from the token).
pub fn session_value(token: &str) -> String {
    use sha2::{Digest, Sha256};
    hex(&Sha256::digest(token.as_bytes()))
}

fn cookie_value(h: &HeaderMap, name: &str) -> Option<String> {
    h.get_all(header::COOKIE).iter().filter_map(|v| v.to_str().ok()).flat_map(|v| v.split(';')).find_map(|c| {
        let (k, val) = c.trim().split_once('=')?;
        (k == name).then(|| val.to_owned())
    })
}

fn bearer(h: &HeaderMap) -> Option<String> {
    let v = h.get(header::AUTHORIZATION)?.to_str().ok()?;
    let rest = v.strip_prefix("Bearer ").or_else(|| v.strip_prefix("bearer "))?;
    Some(rest.trim().to_owned())
}

/// True when the request carries a valid bearer or session cookie (or a
/// `?token=` query — used only by the login redirect, never for API calls).
pub fn authorized(h: &HeaderMap, token: &str) -> bool {
    let want_cookie = session_value(token);
    if let Some(b) = bearer(h) {
        if ct_eq(b.as_bytes(), token.as_bytes()) {
            return true;
        }
    }
    if let Some(c) = cookie_value(h, COOKIE) {
        if ct_eq(c.as_bytes(), want_cookie.as_bytes()) {
            return true;
        }
    }
    false
}

/// Constant-time token check for the login form.
pub fn check_token(candidate: &str, token: &str) -> bool {
    ct_eq(candidate.trim().as_bytes(), token.as_bytes())
}

/// Set-Cookie value for a successful login.
pub fn set_cookie_header(token: &str) -> String {
    format!(
        "{COOKIE}={}; HttpOnly; Secure; SameSite=Lax; Path=/; Max-Age={COOKIE_MAX_AGE}",
        session_value(token)
    )
}

/// Middleware: allow PUBLIC paths, else require a valid bearer or cookie.
/// The token is injected into request extensions by an `Extension<String>` layer.
pub async fn require_auth(Extension(token): Extension<String>, req: Request, next: Next) -> Response {
    let path = req.uri().path();
    if PUBLIC.contains(&path) {
        return next.run(req).await;
    }
    if authorized(req.headers(), &token) {
        return next.run(req).await;
    }
    if path.starts_with("/api") || path.starts_with("/app/api") {
        return (StatusCode::UNAUTHORIZED, "unauthorized").into_response();
    }
    // Browser page: send to the login form with a short back path.
    if req.method() == Method::GET {
        let back = path.strip_prefix('/').unwrap_or("");
        let loc = format!("/login?next=%2F{}", url_encode(back));
        return (StatusCode::SEE_OTHER, [(header::LOCATION, loc)]).into_response();
    }
    (StatusCode::UNAUTHORIZED, "unauthorized").into_response()
}

/// Percent-encode a string for use as a query value.
pub fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(char::from(b));
            }
            _ => {
                use std::fmt::Write;
                let _ = write!(out, "%{b:02X}");
            }
        }
    }
    out
}

/// Only same-origin relative paths are allowed as a post-login target.
pub fn safe_next(next: Option<&str>) -> String {
    match next {
        Some(n) if n.starts_with('/') && !n.starts_with("//") && !n.contains('\\') => n.to_owned(),
        _ => "/".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ct_eq_matches() {
        assert!(ct_eq(b"abc", b"abc"));
        assert!(!ct_eq(b"abc", b"abd"));
        assert!(!ct_eq(b"abc", b"ab"));
    }

    #[test]
    fn session_value_is_not_the_token() {
        let t = "x".repeat(32);
        assert_ne!(session_value(&t), t);
        assert_eq!(session_value(&t).len(), 64);
    }

    #[test]
    fn safe_next_rejects_offsite() {
        assert_eq!(safe_next(Some("/app/x")), "/app/x");
        assert_eq!(safe_next(Some("//evil")), "/");
        assert_eq!(safe_next(Some("https://evil")), "/");
        assert_eq!(safe_next(None), "/");
    }
}
