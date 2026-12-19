//! Server-rendered UI pages (askama + htmx).

use askama::Template;
use axum::{
    Router,
    extract::{DefaultBodyLimit, Multipart, Path, State},
    http::{StatusCode, header},
    response::{Html, IntoResponse, Redirect, Response},
    routing::{get, post},
};
use serde::Deserialize;

use crate::{
    app::AppState,
    error::{AppError, AppResult},
};

mod account;
mod import;
pub mod plan;
mod recipes;
mod settings;
mod shopping;
mod users;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/", get(home))
        .route("/recipes", get(recipes::list).post(recipes::create))
        .route("/recipes/new", get(recipes::new_form))
        .route("/recipes/queue", get(recipes::queue_drafts))
        .route("/recipes/bulk", post(recipes::bulk))
        .route("/recipes/trash", get(recipes::trash))
        .route("/recipes/trash/empty", post(recipes::empty_trash))
        .route("/recipes/{id}/restore", post(recipes::restore))
        .route("/recipes/{id}/purge", post(recipes::purge))
        .route("/recipes/{id}", get(recipes::detail).post(recipes::update))
        .route("/recipes/{id}/edit", get(recipes::edit_form))
        .route(
            "/recipes/{id}/ingredients",
            get(recipes::ingredients_fragment),
        )
        .route("/recipes/{id}/delete", post(recipes::delete))
        .route("/recipes/{id}/photos", post(recipes::add_photos))
        .route(
            "/recipes/{id}/photos/{image}/delete",
            post(recipes::delete_photo),
        )
        .route(
            "/recipes/{id}/photos/{image}/cover",
            post(recipes::cover_photo),
        )
        .route("/images/{name}", get(image))
        .route("/images/thumbs/{name}", get(thumb))
        .route("/users", get(users::page).post(users::create))
        .route("/users/{id}", post(users::update))
        .route("/users/{id}/password", post(users::set_password))
        .route("/users/{id}/active", post(users::set_active))
        .route("/settings", get(settings::page).post(settings::save))
        .route("/settings/clients/revoke", post(settings::revoke_client))
        .route("/import", get(import::page))
        .route("/import/status", get(import::status))
        .route(
            "/import/upload",
            // Exports are large: the handler streams them to disk and
            // enforces DISHED_IMPORT_MAX_MB itself.
            post(import::upload).layer(DefaultBodyLimit::disable()),
        )
        .route("/import/folder", post(import::from_folder))
        .route("/import/review", get(import::review))
        .route("/import/review/{id}/approve", post(import::approve))
        .route("/import/review/{id}/skip", post(import::skip))
        .route("/import/review/{id}/merge", post(import::merge))
        .route("/import/skipped", get(import::skipped))
        .route("/import/skipped/{id}/draft", post(import::skipped_to_draft))
        .route("/import/skipped/{id}/delete", post(import::skipped_delete))
        .route("/plan", get(plan::week).post(plan::add))
        .route("/plan/add", get(plan::add_page))
        .route("/plan/{id}/delete", post(plan::remove))
        .route("/plan/proposals/{id}", get(plan::proposal))
        .route("/plan/proposals/{id}/accept", post(plan::accept))
        .route("/plan/proposals/{id}/reject", post(plan::reject))
        .route("/recipes/{id}/wish", post(plan::wish))
        .route("/recipes/{id}/unwish", post(plan::unwish))
        .route("/shopping", get(shopping::page).post(shopping::add))
        .route("/shopping/list", get(shopping::list))
        .route("/shopping/events", get(shopping::events))
        .route("/shopping/generate", post(shopping::generate))
        .route("/shopping/clear", post(shopping::clear))
        .route("/shopping/{id}/toggle", post(shopping::toggle))
        .route("/shopping/{id}/delete", post(shopping::delete))
        .route("/account", get(account::page))
        .route("/account/name", post(account::save_name))
}

/// The start page is the week plan.
async fn home() -> Redirect {
    Redirect::to("/plan")
}

// ---------------------------------------------------------------------------
// Helpers

fn render<T: Template>(t: &T) -> AppResult<Response> {
    Ok(Html(t.render()?).into_response())
}

/// One-shot message passed via query string after a redirect.
#[derive(Debug, Default, Deserialize)]
pub struct Flash {
    ok: Option<String>,
    err: Option<String>,
}

pub(crate) fn redirect_ok(path: &str, msg: &str) -> Response {
    redirect_msg(path, "ok", msg)
}

pub(crate) fn redirect_err(path: &str, msg: &str) -> Response {
    redirect_msg(path, "err", msg)
}

fn redirect_msg(path: &str, kind: &str, msg: &str) -> Response {
    let q: String = url::form_urlencoded::Serializer::new(String::new())
        .append_pair(kind, msg)
        .finish();
    // The query goes before a #fragment, else the browser drops it.
    let (path, frag) = match path.split_once('#') {
        Some((p, f)) => (p, format!("#{f}")),
        None => (path, String::new()),
    };
    let sep = if path.contains('?') { '&' } else { '?' };
    Redirect::to(&format!("{path}{sep}{q}{frag}")).into_response()
}

/// The fields of a multipart form: text fields in order, and files.
#[derive(Debug, Default)]
pub struct Fields {
    pub text: Vec<(String, String)>,
    /// Non-empty files of the field `photos` (or `photo`).
    pub photos: Vec<Vec<u8>>,
}

impl Fields {
    pub async fn read(mut m: Multipart) -> AppResult<Fields> {
        let mut f = Fields::default();
        while let Some(field) = m
            .next_field()
            .await
            .map_err(|e| AppError::BadRequest(e.to_string()))?
        {
            let name = field.name().unwrap_or_default().to_string();
            let is_file = field.file_name().is_some();
            let bytes = field
                .bytes()
                .await
                .map_err(|e| AppError::BadRequest(e.to_string()))?;
            if is_file {
                if matches!(name.as_str(), "photos" | "photo") && !bytes.is_empty() {
                    f.photos.push(bytes.to_vec());
                }
            } else {
                f.text
                    .push((name, String::from_utf8_lossy(&bytes).into_owned()));
            }
        }
        Ok(f)
    }

    /// First value of a field, trimmed; empty if missing.
    pub fn get(&self, name: &str) -> &str {
        self.text
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.trim())
            .unwrap_or("")
    }
}

fn image_response(bytes: Vec<u8>, mime: &'static str) -> Response {
    (
        [
            (header::CONTENT_TYPE, mime),
            // Names are random and never reused.
            (
                header::CACHE_CONTROL,
                "private, max-age=31536000, immutable",
            ),
        ],
        bytes,
    )
        .into_response()
}

/// `GET /images/{name}`: a recipe photo (behind the login).
async fn image(State(s): State<AppState>, Path(name): Path<String>) -> Response {
    match s.images.load(&name).await {
        Some((bytes, fmt)) => image_response(bytes, fmt.mime()),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

/// `GET /images/thumbs/{name}`: a thumbnail (always JPEG).
async fn thumb(State(s): State<AppState>, Path(name): Path<String>) -> Response {
    match s.images.load_thumb(&name).await {
        Some(bytes) => image_response(bytes, "image/jpeg"),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}
