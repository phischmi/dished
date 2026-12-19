//! HTTP routing: UI, photos, MCP with OAuth, health, static assets.
//!
//! The UI rejects cross-site form posts (`Sec-Fetch-Site` / `Origin` check)
//! and sends a strict CSP plus `X-Frame-Options: DENY`.

pub mod i18n;
pub mod pages;
pub mod views;

use axum::{
    Router,
    extract::{DefaultBodyLimit, Request, State},
    http::{HeaderValue, Method, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use tokio_util::sync::CancellationToken;
use tower_http::{
    limit::RequestBodyLimitLayer, set_header::SetResponseHeaderLayer, trace::TraceLayer,
};

use crate::{app::AppState, auth, mcp};

/// Cache-busting token for static assets.
pub const ASSET_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Linked in the footer of every page. The AGPL asks anyone who runs a
/// modified version as a service to offer its source, so forks point
/// `repository` in Cargo.toml at their own code.
pub const SOURCE_URL: &str = env!("CARGO_PKG_REPOSITORY");

/// Request body limit for the UI: a recipe form with several photos.
const BODY_LIMIT: usize = 8 * crate::images::MAX_BYTES;

pub fn router(state: AppState, shutdown: CancellationToken) -> Router {
    // Machine-facing endpoints, called by Claude's backend. They check their
    // own credentials and need no UI sign-in.
    let mcp_routes = Router::new()
        .nest_service("/mcp", mcp::service(state.clone(), shutdown))
        .layer(RequestBodyLimitLayer::new(4 * 1024 * 1024))
        .layer(middleware::from_fn_with_state(
            state.clone(),
            auth::require_bearer,
        ));
    let oauth_public = Router::new()
        .route(
            "/.well-known/oauth-protected-resource",
            get(auth::oauth::protected_resource),
        )
        .route(
            "/.well-known/oauth-protected-resource/mcp",
            get(auth::oauth::protected_resource),
        )
        .route(
            "/.well-known/oauth-authorization-server",
            get(auth::oauth::authorization_server),
        )
        .route("/oauth/register", post(auth::oauth::register))
        .route("/oauth/token", post(auth::oauth::token))
        .layer(RequestBodyLimitLayer::new(64 * 1024));

    let protected = pages::routes()
        .route(
            "/oauth/authorize",
            get(auth::oauth::authorize_get).post(auth::oauth::authorize_post),
        )
        .route("/account/password", post(auth::change_password))
        .route("/account/sessions/revoke", post(auth::revoke_sessions))
        .layer(middleware::from_fn_with_state(
            state.clone(),
            auth::require_login,
        ));
    let ui = protected
        .route("/login", get(auth::login_get).post(auth::login_post))
        .route("/setup", get(auth::setup_get).post(auth::setup_post))
        .route("/logout", post(auth::logout))
        .route("/lang/{code}", get(i18n::switch))
        .layer(DefaultBodyLimit::max(BODY_LIMIT))
        .layer(middleware::from_fn(htmx_redirect))
        .layer(middleware::from_fn(csrf_guard))
        .layer(SetResponseHeaderLayer::overriding(
            header::X_FRAME_OPTIONS,
            HeaderValue::from_static("DENY"),
        ))
        .layer(SetResponseHeaderLayer::overriding(
            header::CONTENT_SECURITY_POLICY,
            HeaderValue::from_static(
                "default-src 'self'; img-src 'self' data: blob:; style-src 'self'; script-src 'self'; \
                 frame-ancestors 'none'; form-action 'self' https:; base-uri 'none'",
            ),
        ))
        .layer(SetResponseHeaderLayer::overriding(
            header::REFERRER_POLICY,
            HeaderValue::from_static("same-origin"),
        ));

    Router::new()
        .merge(mcp_routes)
        .merge(oauth_public)
        .merge(ui)
        .route("/healthz", get(healthz))
        .route("/static/{file}", get(static_file))
        .route("/sw.js", get(service_worker))
        .route("/apple-touch-icon.png", get(touch_icon))
        .route("/apple-touch-icon-precomposed.png", get(touch_icon))
        .route("/favicon.ico", get(touch_icon))
        .layer(SetResponseHeaderLayer::if_not_present(
            header::X_CONTENT_TYPE_OPTIONS,
            HeaderValue::from_static("nosniff"),
        ))
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

/// Reject cross-site state-changing requests to the UI. The session cookie is
/// SameSite=Lax; this also covers browsers that send cached credentials of a
/// proxy in front of dished.
async fn csrf_guard(req: Request, next: Next) -> Response {
    let unsafe_method = !matches!(*req.method(), Method::GET | Method::HEAD | Method::OPTIONS);
    if unsafe_method {
        let h = req.headers();
        let sec_fetch = h.get("sec-fetch-site").and_then(|v| v.to_str().ok());
        let cross = match sec_fetch {
            Some(v) => !matches!(v, "same-origin" | "none"),
            None => {
                // Fallback: compare Origin with Host.
                match (
                    h.get(header::ORIGIN).and_then(|v| v.to_str().ok()),
                    h.get(header::HOST).and_then(|v| v.to_str().ok()),
                ) {
                    (Some(origin), Some(host)) => {
                        url::Url::parse(origin)
                            .ok()
                            .and_then(|u| {
                                u.host_str().map(|oh| match u.port() {
                                    Some(p) => format!("{oh}:{p}"),
                                    None => oh.to_string(),
                                })
                            })
                            .as_deref()
                            != Some(host)
                    }
                    _ => false,
                }
            }
        };
        if cross {
            tracing::warn!(path = %req.uri().path(), "blocked cross-site request");
            return (StatusCode::FORBIDDEN, "cross-site request blocked").into_response();
        }
    }
    next.run(req).await
}

/// htmx follows redirects inside XHR and would swap the whole target page
/// into a fragment. Turn redirects into `HX-Redirect` for htmx requests so the
/// browser navigates instead.
async fn htmx_redirect(req: Request, next: Next) -> Response {
    let is_htmx = req.headers().contains_key("hx-request");
    let mut resp = next.run(req).await;
    if is_htmx
        && resp.status().is_redirection()
        && let Some(loc) = resp.headers().get(header::LOCATION).cloned()
    {
        *resp.status_mut() = StatusCode::OK;
        resp.headers_mut().remove(header::LOCATION);
        resp.headers_mut().insert("hx-redirect", loc);
    }
    resp
}

async fn healthz(State(s): State<AppState>) -> Response {
    match sqlx::query_scalar::<_, i64>("SELECT 1")
        .fetch_one(&s.db)
        .await
    {
        Ok(_) => axum::Json(serde_json::json!({
            "status": "ok",
            "version": env!("CARGO_PKG_VERSION"),
        }))
        .into_response(),
        Err(e) => {
            tracing::error!(error = ?e, "health check failed");
            (
                StatusCode::SERVICE_UNAVAILABLE,
                axum::Json(serde_json::json!({ "status": "error" })),
            )
                .into_response()
        }
    }
}

/// Served from the root so it may handle the whole site (scope `/`), and
/// revalidated so browsers pick up a new version.
async fn service_worker() -> Response {
    (
        [
            (header::CONTENT_TYPE, "text/javascript; charset=utf-8"),
            (header::CACHE_CONTROL, "no-cache"),
        ],
        include_bytes!("../../static/sw.js").as_slice(),
    )
        .into_response()
}

/// iOS looks for the home screen icon at these fixed root URLs when it does
/// not use the `<link>` of the page (or cannot fetch it), so they are public
/// and revalidated like the service worker.
async fn touch_icon() -> Response {
    (
        [
            (header::CONTENT_TYPE, "image/png"),
            (header::CACHE_CONTROL, "no-cache"),
        ],
        include_bytes!("../../static/apple-touch-icon.png").as_slice(),
    )
        .into_response()
}

/// The web app manifest with `?v=<version>` on its icon URLs, so an
/// installed app and the browser fetch new icons after an update (the icons
/// themselves are cached for good).
fn manifest() -> String {
    let raw = include_str!("../../static/manifest.webmanifest");
    let mut out = String::with_capacity(raw.len() + 64);
    let mut rest = raw;
    while let Some(i) = rest.find("\"/static/") {
        let end = rest[i + 1..].find('"').map_or(rest.len(), |j| i + 1 + j);
        out.push_str(&rest[..end]);
        out.push_str("?v=");
        out.push_str(ASSET_VERSION);
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

async fn static_file(axum::extract::Path(name): axum::extract::Path<String>) -> Response {
    if name == "manifest.webmanifest" {
        // A fixed URL that Chrome re-reads to update an installed app, so it
        // must be revalidated.
        return (
            [
                (header::CONTENT_TYPE, "application/manifest+json"),
                (header::CACHE_CONTROL, "no-cache"),
            ],
            manifest(),
        )
            .into_response();
    }
    let (body, ctype): (&'static [u8], &str) = match name.as_str() {
        "app.css" => (
            include_bytes!("../../static/app.css"),
            "text/css; charset=utf-8",
        ),
        "app.js" => (
            include_bytes!("../../static/app.js"),
            "text/javascript; charset=utf-8",
        ),
        "htmx.min.js" => (
            include_bytes!("../../static/htmx.min.js"),
            "text/javascript; charset=utf-8",
        ),
        "sse.min.js" => (
            include_bytes!("../../static/sse.min.js"),
            "text/javascript; charset=utf-8",
        ),
        "favicon.svg" => (include_bytes!("../../static/favicon.svg"), "image/svg+xml"),
        "logo.svg" => (include_bytes!("../../static/logo.svg"), "image/svg+xml"),
        "apple-touch-icon.png" => (
            include_bytes!("../../static/apple-touch-icon.png"),
            "image/png",
        ),
        "icon-192.png" => (include_bytes!("../../static/icon-192.png"), "image/png"),
        "icon-512.png" => (include_bytes!("../../static/icon-512.png"), "image/png"),
        "icon-maskable-512.png" => (
            include_bytes!("../../static/icon-maskable-512.png"),
            "image/png",
        ),
        _ => return StatusCode::NOT_FOUND.into_response(),
    };
    // Pages and the manifest reference assets with ?v=<version>, so those
    // can be cached for good.
    (
        [
            (header::CONTENT_TYPE, ctype),
            (header::CACHE_CONTROL, "public, max-age=604800, immutable"),
        ],
        body,
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    #[test]
    fn manifest_icons_carry_the_version() {
        let m = super::manifest();
        let v: serde_json::Value = serde_json::from_str(&m).unwrap();
        let icons = v["icons"].as_array().unwrap();
        assert!(!icons.is_empty());
        for i in icons {
            let src = i["src"].as_str().unwrap();
            assert!(
                src.ends_with(&format!("?v={}", super::ASSET_VERSION)),
                "{src}"
            );
        }
    }
}
