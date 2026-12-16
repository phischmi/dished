//! Built-in login for the web UI, shared in spirit with oxwire, easy-rustic
//! and dial-in, but with user accounts: every person signs in with user name
//! and password (Argon2id); session cookies identify the user.
//!
//! Until the first account exists, `/setup` asks for a one-time setup code
//! that is only written to the server log, so nobody else can claim a fresh
//! instance. That first account is a chef; chefs add everyone else.
//!
//! * Session cookies hold 256 random bits (stored as SHA-256), are
//!   `HttpOnly`, `SameSite=Lax` and `Secure` behind https, and expire after
//!   90 days without use. Deactivating a user ends their sessions.
//! * Failed attempts are slowed down; after ten failures in 15 minutes
//!   sign-in pauses.
//! * Redirects after sign-in only go to local paths.
//! * Changing a password signs out the user's other sessions;
//!   `dished reset-password <user>` sets a new one from the command line.

pub mod oauth;

use std::{
    collections::VecDeque,
    sync::Mutex,
    time::{Duration, Instant},
};

use anyhow::{Result, anyhow};
use argon2::{
    Argon2,
    password_hash::{PasswordHasher, PasswordVerifier},
};
use askama::Template;
use axum::{
    Form,
    extract::{FromRequestParts, Query, Request, State},
    http::{HeaderMap, HeaderValue, Method, StatusCode, header, request::Parts},
    middleware::Next,
    response::{Html, IntoResponse, Redirect, Response},
};
use serde::Deserialize;

use crate::{
    app::AppState,
    db::{
        self,
        users::{Role, User},
    },
    error::{AppError, AppResult},
    util::ct_eq,
    web::i18n::{Lang, Tr, referer_path},
};

pub const COOKIE: &str = "dished_session";
pub const MIN_LEN: usize = 10;
const MAX_LEN: usize = 256;
/// At most this many failed attempts per window, then wait.
const MAX_FAILURES: usize = 10;
const WINDOW: Duration = Duration::from_secs(15 * 60);
const FAIL_DELAY: Duration = Duration::from_millis(700);

/// In-memory state: failed attempts (for the whole instance – a household
/// is small) and the setup code while no account exists.
#[derive(Default)]
pub struct LoginGuard {
    failures: Mutex<VecDeque<Instant>>,
    setup_code: Mutex<Option<String>>,
}

impl LoginGuard {
    /// Seconds until the next attempt is allowed, if currently locked.
    fn locked_for(&self) -> Option<u64> {
        let mut f = self.failures.lock().unwrap();
        while f.front().is_some_and(|t| t.elapsed() >= WINDOW) {
            f.pop_front();
        }
        (f.len() >= MAX_FAILURES).then(|| (WINDOW.saturating_sub(f[0].elapsed())).as_secs() + 1)
    }

    fn record_failure(&self) {
        self.failures.lock().unwrap().push_back(Instant::now());
    }

    fn reset_failures(&self) {
        self.failures.lock().unwrap().clear();
    }

    /// The current setup code; generated (and logged) on first use.
    pub fn setup_code(&self, base_url: &str) -> String {
        let mut c = self.setup_code.lock().unwrap();
        if let Some(code) = c.as_ref() {
            return code.clone();
        }
        let code = new_setup_code();
        tracing::warn!(
            "No account exists yet. Open {base_url}/setup and enter the setup code {code}"
        );
        *c = Some(code.clone());
        code
    }

    fn check_setup_code(&self, input: &str) -> bool {
        let norm = |s: &str| {
            s.chars()
                .filter(|c| c.is_ascii_alphanumeric())
                .collect::<String>()
                .to_ascii_uppercase()
        };
        self.setup_code
            .lock()
            .unwrap()
            .as_deref()
            .is_some_and(|c| ct_eq(&norm(c), &norm(input)))
    }

    fn clear_setup_code(&self) {
        *self.setup_code.lock().unwrap() = None;
    }
}

/// 12 characters from an alphabet without look-alikes, e.g. `K7QM-2XWP-9HDA`.
fn new_setup_code() -> String {
    const ALPHABET: &[u8; 32] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
    let mut buf = [0u8; 12];
    rand::fill(&mut buf[..]);
    let chars: Vec<char> = buf
        .iter()
        .map(|b| ALPHABET[(*b % 32) as usize] as char)
        .collect();
    chars
        .chunks(4)
        .map(|c| c.iter().collect::<String>())
        .collect::<Vec<_>>()
        .join("-")
}

/// A random password for `reset-password`: 16 characters from the same
/// alphabet, in groups of four.
pub fn random_password() -> String {
    format!("{}-{}", new_setup_code(), &new_setup_code()[..4])
}

// ---------------------------------------------------------------------------
// Password storage

fn hash_sync(pw: &str) -> Result<String> {
    let mut salt = [0u8; 16];
    rand::fill(&mut salt[..]);
    Ok(Argon2::default()
        .hash_password_with_salt(pw.as_bytes(), &salt)
        .map_err(|e| anyhow!("hashing password: {e}"))?
        .to_string())
}

/// Checks against a PHC string; its parameters (not the defaults) apply.
fn verify_sync(pw: &str, phc: &str) -> bool {
    Argon2::default()
        .verify_password(pw.as_bytes(), phc)
        .is_ok()
}

/// Hash a password off the async runtime.
pub async fn hash_password(pw: &str) -> Result<String> {
    let pw = pw.to_string();
    tokio::task::spawn_blocking(move || hash_sync(&pw)).await?
}

async fn verify_password(pw: &str, phc: String) -> Result<bool> {
    let pw = pw.to_string();
    Ok(tokio::task::spawn_blocking(move || verify_sync(&pw, &phc)).await?)
}

/// Whether the first account still has to be created.
pub async fn needs_setup(db: &db::Db) -> Result<bool> {
    Ok(db::users::count(db).await? == 0)
}

/// Set a new password for `username` and sign them out everywhere (CLI).
pub async fn reset_password(db: &db::Db, username: &str, pw: &str) -> Result<()> {
    let Some(u) = db::users::by_username(db, username).await? else {
        anyhow::bail!("no user named {username:?}");
    };
    db::users::set_password_hash(db, u.id, &hash_password(pw).await?).await?;
    db::ui_sessions::delete_for_user(db, u.id, None).await?;
    Ok(())
}

/// Checks for a new password; the message is shown to the user.
pub fn check_new_password(pw: &str, pw2: &str, lang: Lang) -> Result<(), String> {
    if pw != pw2 {
        return Err(lang.tr().login_passwords_differ.into());
    }
    let n = pw.chars().count();
    if n < MIN_LEN {
        return Err((lang.tr().login_password_too_short)(&MIN_LEN));
    }
    if n > MAX_LEN {
        return Err(lang.tr().login_password_too_long.into());
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// The signed-in user

/// The signed-in user, put into the request by [`require_login`]. Handlers
/// behind the login take it as an argument.
#[derive(Debug, Clone)]
pub struct Me(pub User);

impl std::ops::Deref for Me {
    type Target = User;
    fn deref(&self) -> &User {
        &self.0
    }
}

impl Me {
    /// Fails with 403 unless the user is a chef.
    pub fn chef(&self) -> AppResult<()> {
        if self.role == Role::Chef {
            Ok(())
        } else {
            Err(AppError::Forbidden)
        }
    }
}

impl<S: Send + Sync> FromRequestParts<S> for Me {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Self::Rejection> {
        parts
            .extensions
            .get::<Me>()
            .cloned()
            .ok_or_else(|| AppError::Internal(anyhow!("route without require_login")))
    }
}

// ---------------------------------------------------------------------------
// Cookies

pub fn session_cookie(h: &HeaderMap) -> Option<String> {
    h.get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|p| p.trim().split_once('='))
        .find(|(k, _)| *k == COOKIE)
        .map(|(_, v)| v.to_string())
        .filter(|v| !v.is_empty())
}

fn set_cookie(resp: &mut Response, s: &AppState, value: &str, max_age: i64) {
    let secure = if s.cfg.secure_cookies() {
        "; Secure"
    } else {
        ""
    };
    let c = format!("{COOKIE}={value}; Path=/; Max-Age={max_age}; HttpOnly; SameSite=Lax{secure}");
    if let Ok(v) = HeaderValue::from_str(&c) {
        resp.headers_mut().append(header::SET_COOKIE, v);
    }
}

fn issue_cookie(resp: &mut Response, s: &AppState, token: &str) {
    set_cookie(resp, s, token, db::ui_sessions::IDLE_SECS);
}

/// Local path to continue to after login. Never another origin, never the
/// login pages themselves.
fn safe_next(next: Option<&str>) -> String {
    next.filter(|p| {
        p.starts_with('/')
            && !p.starts_with("//")
            && !p.contains('\\')
            && p.len() < 2048
            && !["/login", "/setup", "/logout"]
                .iter()
                .any(|x| p.starts_with(x))
    })
    .unwrap_or("/")
    .to_string()
}

fn login_redirect(target: &str, next: &str) -> Response {
    if next == "/" {
        return Redirect::to(target).into_response();
    }
    let q: String = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("next", next)
        .finish();
    Redirect::to(&format!("{target}?{q}")).into_response()
}

/// The user of a valid session cookie, if any.
async fn session_user(s: &AppState, h: &HeaderMap) -> Result<Option<(User, bool)>> {
    let Some(token) = session_cookie(h) else {
        return Ok(None);
    };
    let Some(v) = db::ui_sessions::validate(&s.db, &token).await? else {
        return Ok(None);
    };
    Ok(db::users::get(&s.db, v.user_id)
        .await?
        .filter(|u| u.active)
        .map(|u| (u, v.refreshed)))
}

// ---------------------------------------------------------------------------
// Middleware

/// Protects the web UI: without a valid session, go to `/login` (or
/// `/setup` on a fresh instance).
pub async fn require_login(State(s): State<AppState>, mut req: Request, next: Next) -> Response {
    match session_user(&s, req.headers()).await {
        Ok(Some((user, refreshed))) => {
            let token = session_cookie(req.headers()).unwrap_or_default();
            req.extensions_mut().insert(Me(user));
            let mut resp = next.run(req).await;
            if refreshed {
                issue_cookie(&mut resp, &s, &token);
            }
            return resp;
        }
        Ok(None) => {}
        Err(e) => return AppError::Internal(e).into_response(),
    }
    // Not signed in: remember where the user wanted to go. For htmx and form
    // posts that is the page they are on, not the fragment/action URL.
    let h = req.headers();
    let wanted = if req.method() == Method::GET && !h.contains_key("hx-request") {
        req.uri().path_and_query().map(|p| p.as_str().to_string())
    } else {
        referer_path(h)
    };
    let next = safe_next(wanted.as_deref());
    let target = match needs_setup(&s.db).await {
        Ok(false) => "/login",
        Ok(true) => "/setup",
        Err(e) => return AppError::Internal(e).into_response(),
    };
    login_redirect(target, &next)
}

// ---------------------------------------------------------------------------
// Pages

#[derive(Template)]
#[template(path = "login.html")]
struct LoginPage {
    t: &'static Tr,
    lang: Lang,
    title: String,
    nav: &'static str,
    me: Option<User>,
    setup: bool,
    error: Option<String>,
    next: String,
    min_len: usize,
    username: String,
    display_name: String,
}

struct Prefill {
    username: String,
    display_name: String,
}

fn render(
    lang: Lang,
    setup: bool,
    error: Option<String>,
    next: String,
    prefill: Prefill,
    status: StatusCode,
) -> AppResult<Response> {
    let t = lang.tr();
    let page = LoginPage {
        t,
        lang,
        title: if setup { t.setup_title } else { t.login_title }.into(),
        nav: "",
        me: None,
        setup,
        error,
        next,
        min_len: MIN_LEN,
        username: prefill.username,
        display_name: prefill.display_name,
    };
    Ok((status, Html(page.render()?)).into_response())
}

fn empty() -> Prefill {
    Prefill {
        username: String::new(),
        display_name: String::new(),
    }
}

fn locked_msg(lang: Lang, secs: u64) -> String {
    let min = secs.div_ceil(60);
    (lang.tr().login_locked)(min as i64)
}

#[derive(Debug, Deserialize)]
pub struct NextQuery {
    next: Option<String>,
}

pub async fn login_get(
    State(s): State<AppState>,
    lang: Lang,
    headers: HeaderMap,
    Query(q): Query<NextQuery>,
) -> AppResult<Response> {
    let next = safe_next(q.next.as_deref());
    if session_user(&s, &headers).await?.is_some() {
        return Ok(Redirect::to(&next).into_response());
    }
    if needs_setup(&s.db).await? {
        return Ok(login_redirect("/setup", &next));
    }
    render(lang, false, None, next, empty(), StatusCode::OK)
}

#[derive(Debug, Deserialize)]
pub struct LoginForm {
    #[serde(default)]
    username: String,
    #[serde(default)]
    password: String,
    next: Option<String>,
}

/// A valid Argon2 hash of nothing in particular: unknown user names are
/// checked against it, so they take as long as wrong passwords.
const DUMMY_HASH: &str = "$argon2id$v=19$m=19456,t=2,p=1$dpmSttlln0AmGNHRCEVVUg$rWMRR4wSmXOb8GHmTiYUOnbNi93ExGkIjGQqgwYzksQ";

pub async fn login_post(
    State(s): State<AppState>,
    lang: Lang,
    headers: HeaderMap,
    Form(f): Form<LoginForm>,
) -> AppResult<Response> {
    let next = safe_next(f.next.as_deref());
    let prefill = Prefill {
        username: f.username.trim().to_string(),
        display_name: String::new(),
    };
    if let Some(secs) = s.login.locked_for() {
        return render(
            lang,
            false,
            Some(locked_msg(lang, secs)),
            next,
            prefill,
            StatusCode::TOO_MANY_REQUESTS,
        );
    }
    let user = db::users::by_username(&s.db, &f.username).await?;
    let hash = user
        .as_ref()
        .map(|u| u.password_hash.clone())
        .unwrap_or_else(|| DUMMY_HASH.into());
    let ok = verify_password(&f.password, hash).await?;
    let user = match user {
        Some(u) if ok && u.active => u,
        Some(u) if ok => {
            tracing::warn!(user = %u.username, "sign-in of a deactivated user");
            let msg = lang.tr().login_deactivated.into();
            return render(lang, false, Some(msg), next, prefill, StatusCode::FORBIDDEN);
        }
        _ => {
            s.login.record_failure();
            tracing::warn!("failed login to the web UI");
            tokio::time::sleep(FAIL_DELAY).await;
            let msg = lang.tr().login_wrong_password.into();
            return render(
                lang,
                false,
                Some(msg),
                next,
                prefill,
                StatusCode::UNAUTHORIZED,
            );
        }
    };
    s.login.reset_failures();
    start_session(&s, &headers, user.id, &next).await
}

async fn start_session(
    s: &AppState,
    h: &HeaderMap,
    user_id: i64,
    next: &str,
) -> AppResult<Response> {
    let ua = h.get(header::USER_AGENT).and_then(|v| v.to_str().ok());
    let token = db::ui_sessions::create(&s.db, user_id, ua).await?;
    let mut resp = Redirect::to(next).into_response();
    issue_cookie(&mut resp, s, &token);
    Ok(resp)
}

pub async fn setup_get(
    State(s): State<AppState>,
    lang: Lang,
    Query(q): Query<NextQuery>,
) -> AppResult<Response> {
    let next = safe_next(q.next.as_deref());
    if !needs_setup(&s.db).await? {
        return Ok(login_redirect("/login", &next));
    }
    s.login.setup_code(&s.cfg.base());
    render(lang, true, None, next, empty(), StatusCode::OK)
}

#[derive(Debug, Deserialize)]
pub struct SetupForm {
    #[serde(default)]
    code: String,
    #[serde(default)]
    username: String,
    #[serde(default)]
    display_name: String,
    #[serde(default)]
    password: String,
    #[serde(default)]
    password2: String,
    next: Option<String>,
}

pub async fn setup_post(
    State(s): State<AppState>,
    lang: Lang,
    headers: HeaderMap,
    Form(f): Form<SetupForm>,
) -> AppResult<Response> {
    let next = safe_next(f.next.as_deref());
    if !needs_setup(&s.db).await? {
        return Ok(login_redirect("/login", &next));
    }
    let prefill = || Prefill {
        username: f.username.trim().to_string(),
        display_name: f.display_name.trim().to_string(),
    };
    if let Some(secs) = s.login.locked_for() {
        return render(
            lang,
            true,
            Some(locked_msg(lang, secs)),
            next,
            prefill(),
            StatusCode::TOO_MANY_REQUESTS,
        );
    }
    s.login.setup_code(&s.cfg.base());
    if !s.login.check_setup_code(&f.code) {
        s.login.record_failure();
        tokio::time::sleep(FAIL_DELAY).await;
        let msg = lang.tr().login_setup_code_wrong.into();
        return render(
            lang,
            true,
            Some(msg),
            next,
            prefill(),
            StatusCode::UNAUTHORIZED,
        );
    }
    let username = f.username.trim();
    if !db::users::valid_username(username) {
        let msg = lang.tr().username_invalid.into();
        return render(
            lang,
            true,
            Some(msg),
            next,
            prefill(),
            StatusCode::BAD_REQUEST,
        );
    }
    if let Err(msg) = check_new_password(&f.password, &f.password2, lang) {
        return render(
            lang,
            true,
            Some(msg),
            next,
            prefill(),
            StatusCode::BAD_REQUEST,
        );
    }
    let display = match f.display_name.trim() {
        "" => username,
        d => d,
    };
    let hash = hash_password(&f.password).await?;
    let id = db::users::create(&s.db, username, display, &hash, Role::Chef).await?;
    s.login.clear_setup_code();
    s.login.reset_failures();
    tracing::info!(user = %username, "first account (chef) created");
    start_session(&s, &headers, id, &next).await
}

pub async fn logout(State(s): State<AppState>, headers: HeaderMap) -> AppResult<Response> {
    if let Some(t) = session_cookie(&headers) {
        db::ui_sessions::delete(&s.db, &t).await?;
    }
    let mut resp = Redirect::to("/login").into_response();
    set_cookie(&mut resp, &s, "", 0);
    Ok(resp)
}

// ---------------------------------------------------------------------------
// Account actions (behind `require_login`)

#[derive(Debug, Deserialize)]
pub struct PasswordForm {
    #[serde(default)]
    current: String,
    #[serde(default)]
    password: String,
    #[serde(default)]
    password2: String,
}

/// Change one's own password; signs out one's other browsers.
pub async fn change_password(
    State(s): State<AppState>,
    lang: Lang,
    me: Me,
    headers: HeaderMap,
    Form(f): Form<PasswordForm>,
) -> AppResult<Response> {
    use crate::web::pages::{redirect_err, redirect_ok};
    const BACK: &str = "/account#login";
    if let Some(secs) = s.login.locked_for() {
        return Ok(redirect_err(BACK, &locked_msg(lang, secs)));
    }
    let hash = db::users::password_hash(&s.db, me.id)
        .await?
        .unwrap_or_default();
    if !verify_password(&f.current, hash).await? {
        s.login.record_failure();
        tokio::time::sleep(FAIL_DELAY).await;
        return Ok(redirect_err(BACK, lang.tr().login_current_password_wrong));
    }
    if let Err(msg) = check_new_password(&f.password, &f.password2, lang) {
        return Ok(redirect_err(BACK, &msg));
    }
    db::users::set_password_hash(&s.db, me.id, &hash_password(&f.password).await?).await?;
    db::ui_sessions::delete_for_user(&s.db, me.id, session_cookie(&headers).as_deref()).await?;
    Ok(redirect_ok(BACK, lang.tr().login_password_changed))
}

/// Sign out one's other browsers.
pub async fn revoke_sessions(
    State(s): State<AppState>,
    lang: Lang,
    me: Me,
    headers: HeaderMap,
) -> AppResult<Response> {
    let n =
        db::ui_sessions::delete_for_user(&s.db, me.id, session_cookie(&headers).as_deref()).await?;
    let msg = (lang.tr().login_signed_out_others)(n as i64);
    Ok(crate::web::pages::redirect_ok("/account#login", &msg))
}

// ---------------------------------------------------------------------------
// MCP endpoint: OAuth access token or the optional static token

/// Extract the bearer token from the Authorization header.
pub fn bearer(req: &Request) -> Option<&str> {
    let v = req.headers().get(header::AUTHORIZATION)?.to_str().ok()?;
    let (scheme, token) = v.split_once(' ')?;
    scheme
        .eq_ignore_ascii_case("bearer")
        .then(|| token.trim())
        .filter(|t| !t.is_empty())
}

/// Middleware protecting `/mcp`.
pub async fn require_bearer(State(state): State<AppState>, req: Request, next: Next) -> Response {
    let token = bearer(&req).map(str::to_string);
    let valid = match token.as_deref() {
        None => false,
        Some(t) => {
            if state
                .cfg
                .mcp_static_token
                .as_ref()
                .is_some_and(|s| crate::util::ct_eq(&s.0, t))
            {
                true
            } else {
                match db::oauth::validate_access(&state.db, t).await {
                    Ok(client) => client.is_some(),
                    Err(e) => {
                        tracing::error!(error = ?e, "token validation failed");
                        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
                    }
                }
            }
        }
    };
    if valid {
        return next.run(req).await;
    }
    let metadata = format!(
        "{}/.well-known/oauth-protected-resource/mcp",
        state.cfg.base()
    );
    let had_token = token.is_some();
    let challenge = if had_token {
        format!(
            "Bearer resource_metadata=\"{metadata}\", error=\"invalid_token\", \
             error_description=\"The access token is invalid or expired\""
        )
    } else {
        format!(
            "Bearer resource_metadata=\"{metadata}\", scope=\"{}\"",
            oauth::SCOPE
        )
    };
    let mut resp = (
        StatusCode::UNAUTHORIZED,
        axum::Json(serde_json::json!({
            "error": if had_token { "invalid_token" } else { "unauthorized" },
            "error_description": "Bearer token required"
        })),
    )
        .into_response();
    if let Ok(v) = HeaderValue::from_str(&challenge) {
        resp.headers_mut().insert(header::WWW_AUTHENTICATE, v);
    }
    resp
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_roundtrip() {
        let h = hash_sync("correct horse battery").unwrap();
        assert!(h.starts_with("$argon2id$v=19$m=19456,t=2,p=1$"));
        assert!(verify_sync("correct horse battery", &h));
        assert!(!verify_sync("correct horse batterie", &h));
        assert!(!verify_sync("x", "not a hash"));
        assert!(!verify_sync("", DUMMY_HASH));
    }

    #[test]
    fn setup_code_format_and_check() {
        let g = LoginGuard::default();
        let c = g.setup_code("http://x");
        assert_eq!(c.len(), 14);
        assert_eq!(g.setup_code("http://x"), c, "stable until cleared");
        assert!(g.check_setup_code(&c.to_lowercase().replace('-', " ")));
        assert!(!g.check_setup_code("AAAA-AAAA-AAAA"));
        g.clear_setup_code();
        assert!(!g.check_setup_code(&c));
        assert_eq!(random_password().len(), 19);
    }

    #[test]
    fn next_is_local_only() {
        assert_eq!(safe_next(Some("/recipes?q=x")), "/recipes?q=x");
        assert_eq!(safe_next(Some("//evil.example")), "/");
        assert_eq!(safe_next(Some("https://evil.example")), "/");
        assert_eq!(safe_next(Some("/\\evil")), "/");
        assert_eq!(safe_next(Some("/login?next=/x")), "/");
        assert_eq!(safe_next(None), "/");
    }

    #[test]
    fn lockout_after_failures() {
        let g = LoginGuard::default();
        for _ in 0..MAX_FAILURES - 1 {
            g.record_failure();
        }
        assert!(g.locked_for().is_none());
        g.record_failure();
        assert!(g.locked_for().is_some_and(|s| s > 800));
        g.reset_failures();
        assert!(g.locked_for().is_none());
    }
}
