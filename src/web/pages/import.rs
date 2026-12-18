//! Instagram import (upload or import folder) and the review of the drafts
//! the assistant made. Chefs only.

use askama::Template;
use axum::{
    Form,
    extract::{Multipart, Path, Query, State},
    http::HeaderMap,
    response::{Html, IntoResponse, Response},
};
use serde::Deserialize;
use tokio::io::AsyncWriteExt;

use super::{Flash, redirect_err, redirect_ok, render};
use crate::{
    app::AppState,
    auth::Me,
    db::{
        self,
        imports::{Counts, ReviewItem, SkippedPost, similar_titles},
        recipes::{RecipeInput, Status},
        users::User,
    },
    error::{AppError, AppResult},
    import::{Failure, Job, drafts::title_from_caption, folder_entries, folder_entry},
    util::random_token,
    web::i18n::{Lang, Tr},
};

#[derive(Template)]
#[template(path = "_import_status.html")]
struct StatusFragment {
    t: &'static Tr,
    job: Option<Job>,
}

impl StatusFragment {
    fn progress_text(&self) -> String {
        self.job.as_ref().map_or_else(String::new, |j| {
            (self.t.import_progress)(j.posts_seen as i64, j.new_posts as i64, j.known as i64)
        })
    }

    fn media_text(&self) -> String {
        self.job.as_ref().map_or_else(String::new, |j| {
            (self.t.import_media)(j.photos as i64, j.videos as i64, j.media_failed as i64)
        })
    }

    fn restored_text(&self) -> String {
        match &self.job {
            Some(j) if j.restored > 0 => (self.t.import_restored)(j.restored as i64),
            _ => String::new(),
        }
    }

    fn failure_text(&self) -> String {
        match self.job.as_ref().and_then(|j| j.failure.as_ref()) {
            Some(Failure::NoPosts) => self.t.import_failed_no_posts.into(),
            Some(Failure::Unreadable(e)) => format!("{} {e}", self.t.import_failed_unreadable),
            None => String::new(),
        }
    }
}

#[derive(Template)]
#[template(path = "import.html")]
struct Page {
    t: &'static Tr,
    lang: Lang,
    title: String,
    nav: &'static str,
    me: Option<User>,
    flash: Flash,
    status: StatusFragment,
    running: bool,
    counts: Counts,
    review: i64,
    folder: Vec<String>,
    folder_path: String,
    max_mb: u64,
}

pub async fn page(
    State(s): State<AppState>,
    lang: Lang,
    me: Me,
    Query(flash): Query<Flash>,
) -> AppResult<Response> {
    me.chef()?;
    let t = lang.tr();
    let dir = s.cfg.import_dir();
    let folder = tokio::task::spawn_blocking(move || folder_entries(&dir))
        .await
        .map_err(anyhow::Error::from)?;
    render(&Page {
        t,
        lang,
        title: t.nav_import.into(),
        nav: "import",
        me: Some(me.0),
        flash,
        running: s.importer.running(),
        status: StatusFragment {
            t,
            job: s.importer.status(),
        },
        counts: db::imports::counts(&s.db).await?,
        review: db::imports::review_count(&s.db).await?,
        folder,
        folder_path: s.cfg.import_dir().display().to_string(),
        max_mb: s.cfg.import_max_bytes / (1024 * 1024),
    })
}

/// `GET /import/status`: the progress box, polled while an import runs.
/// When the import is done, the whole page reloads to show the new counts.
pub async fn status(
    State(s): State<AppState>,
    lang: Lang,
    me: Me,
    headers: HeaderMap,
) -> AppResult<Response> {
    me.chef()?;
    let job = s.importer.status();
    let done = !job.as_ref().is_some_and(|j| j.running);
    if done && headers.contains_key("hx-request") {
        return Ok(([("hx-refresh", "true")], "").into_response());
    }
    Ok(Html(StatusFragment { t: lang.tr(), job }.render()?).into_response())
}

/// `POST /import/upload`: stream the uploaded ZIP to disk, then import it in
/// the background.
pub async fn upload(
    State(s): State<AppState>,
    lang: Lang,
    me: Me,
    mut m: Multipart,
) -> AppResult<Response> {
    me.chef()?;
    let t = lang.tr();
    if s.importer.running() {
        return Ok(redirect_err("/import", t.import_already_running));
    }
    let dir = s.cfg.import_dir().join(".uploads");
    tokio::fs::create_dir_all(&dir)
        .await
        .map_err(anyhow::Error::from)?;
    let max = s.cfg.import_max_bytes;
    let mut saved = None;
    while let Some(mut field) = m
        .next_field()
        .await
        .map_err(|e| AppError::BadRequest(e.to_string()))?
    {
        if field.name() != Some("export") || field.file_name().is_none_or(str::is_empty) {
            continue;
        }
        let label = field
            .file_name()
            .unwrap_or("export.zip")
            .chars()
            .filter(|c| !c.is_control())
            .take(120)
            .collect::<String>();
        let path = dir.join(format!("{}.zip", random_token(12)));
        let mut file = tokio::fs::File::create(&path)
            .await
            .map_err(anyhow::Error::from)?;
        let mut size: u64 = 0;
        let res: Result<(), Response> = async {
            while let Some(chunk) = field
                .chunk()
                .await
                .map_err(|_| redirect_err("/import", t.import_upload_broken))?
            {
                size += chunk.len() as u64;
                if size > max {
                    return Err(redirect_err(
                        "/import",
                        &(t.import_upload_too_large)(max / (1024 * 1024)),
                    ));
                }
                file.write_all(&chunk)
                    .await
                    .map_err(|_| redirect_err("/import", t.import_upload_broken))?;
            }
            file.flush()
                .await
                .map_err(|_| redirect_err("/import", t.import_upload_broken))?;
            Ok(())
        }
        .await;
        drop(file);
        if let Err(resp) = res {
            let _ = tokio::fs::remove_file(&path).await;
            return Ok(resp);
        }
        if size == 0 {
            let _ = tokio::fs::remove_file(&path).await;
            continue;
        }
        saved = Some((path, label));
        break;
    }
    let Some((path, label)) = saved else {
        return Ok(redirect_err("/import", t.import_upload_missing));
    };
    if !s.importer.start(s.clone(), path.clone(), label, true) {
        let _ = tokio::fs::remove_file(&path).await;
        return Ok(redirect_err("/import", t.import_already_running));
    }
    Ok(redirect_ok("/import", t.import_started))
}

#[derive(Debug, Deserialize)]
pub struct FolderForm {
    #[serde(default)]
    name: String,
}

/// `POST /import/folder`: import a ZIP file or folder from the import folder.
pub async fn from_folder(
    State(s): State<AppState>,
    lang: Lang,
    me: Me,
    Form(f): Form<FolderForm>,
) -> AppResult<Response> {
    me.chef()?;
    let t = lang.tr();
    let dir = s.cfg.import_dir();
    let name = f.name.clone();
    let path = tokio::task::spawn_blocking(move || folder_entry(&dir, &name))
        .await
        .map_err(anyhow::Error::from)?
        .ok_or(AppError::NotFound)?;
    if !s.importer.start(s.clone(), path, f.name, false) {
        return Ok(redirect_err("/import", t.import_already_running));
    }
    Ok(redirect_ok("/import", t.import_started))
}

// ---------------------------------------------------------------------------
// Review

pub struct Duplicate {
    pub id: i64,
    pub title: String,
    pub draft: bool,
}

pub struct ReviewCard {
    pub item: ReviewItem,
    pub posted: String,
    pub duplicates: Vec<Duplicate>,
}

#[derive(Template)]
#[template(path = "review.html")]
struct ReviewPage {
    t: &'static Tr,
    lang: Lang,
    title: String,
    nav: &'static str,
    me: Option<User>,
    flash: Flash,
    cards: Vec<ReviewCard>,
    total: i64,
}

const REVIEW_PAGE: i64 = 30;

pub async fn review(
    State(s): State<AppState>,
    lang: Lang,
    me: Me,
    Query(flash): Query<Flash>,
) -> AppResult<Response> {
    me.chef()?;
    let t = lang.tr();
    let items = db::imports::review_list(&s.db, REVIEW_PAGE).await?;
    let titles = db::imports::titles(&s.db).await?;
    let cards = items
        .into_iter()
        .map(|item| {
            let duplicates = titles
                .iter()
                .filter(|(id, title, _)| {
                    *id != item.recipe_id && similar_titles(&item.title, title)
                })
                .take(5)
                .map(|(id, title, status)| Duplicate {
                    id: *id,
                    title: title.clone(),
                    draft: status == "draft",
                })
                .collect();
            ReviewCard {
                posted: item
                    .posted_at
                    .map(|ts| (t.posted_on)(&lang.day(ts)))
                    .unwrap_or_default(),
                item,
                duplicates,
            }
        })
        .collect();
    render(&ReviewPage {
        t,
        lang,
        title: t.review_title.into(),
        nav: "import",
        me: Some(me.0),
        flash,
        cards,
        total: db::imports::review_count(&s.db).await?,
    })
}

/// After a review action: htmx removes the card, a plain form reloads.
fn done(headers: &HeaderMap, msg: &str) -> Response {
    if headers.contains_key("hx-request") {
        Html("").into_response()
    } else {
        redirect_ok("/import/review", msg)
    }
}

async fn draft_from_import(s: &AppState, id: i64) -> AppResult<()> {
    let r = db::recipes::get(&s.db, id)
        .await?
        .ok_or(AppError::NotFound)?;
    if !r.is_draft() {
        return Err(AppError::NotFound);
    }
    Ok(())
}

pub async fn approve(
    State(s): State<AppState>,
    lang: Lang,
    me: Me,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> AppResult<Response> {
    me.chef()?;
    draft_from_import(&s, id).await?;
    db::imports::approve(&s.db, id).await?;
    Ok(done(&headers, lang.tr().review_approved))
}

pub async fn skip(
    State(s): State<AppState>,
    lang: Lang,
    me: Me,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> AppResult<Response> {
    me.chef()?;
    draft_from_import(&s, id).await?;
    let files = db::imports::skip(&s.db, id).await?;
    s.images.remove(&files).await;
    Ok(done(&headers, lang.tr().review_skipped))
}

#[derive(Debug, Deserialize)]
pub struct MergeForm {
    target: i64,
}

pub async fn merge(
    State(s): State<AppState>,
    lang: Lang,
    me: Me,
    headers: HeaderMap,
    Path(id): Path<i64>,
    Form(f): Form<MergeForm>,
) -> AppResult<Response> {
    me.chef()?;
    draft_from_import(&s, id).await?;
    if !db::imports::merge(&s.db, id, f.target).await? {
        return Err(AppError::NotFound);
    }
    Ok(done(&headers, lang.tr().review_merged))
}

// ---------------------------------------------------------------------------
// Skipped posts: turn into a draft by hand, or delete for good

pub struct SkippedCard {
    pub post: SkippedPost,
    pub posted: String,
    pub status: &'static str,
    pub reason: String,
}

#[derive(Template)]
#[template(path = "skipped.html")]
struct SkippedPage {
    t: &'static Tr,
    lang: Lang,
    title: String,
    nav: &'static str,
    me: Option<User>,
    flash: Flash,
    cards: Vec<SkippedCard>,
    total: i64,
}

const SKIPPED_PAGE: i64 = 50;

pub async fn skipped(
    State(s): State<AppState>,
    lang: Lang,
    me: Me,
    Query(flash): Query<Flash>,
) -> AppResult<Response> {
    me.chef()?;
    let t = lang.tr();
    let cards = db::imports::skipped_list(&s.db, SKIPPED_PAGE)
        .await?
        .into_iter()
        .map(|post| SkippedCard {
            posted: post
                .posted_at
                .map(|ts| (t.posted_on)(&lang.day(ts)))
                .unwrap_or_default(),
            status: if post.status == "skipped" {
                t.import_count_skipped
            } else {
                t.import_count_not_recipe
            },
            reason: if post.note.is_empty() {
                String::new()
            } else {
                (t.skipped_reason)(&post.note)
            },
            post,
        })
        .collect();
    render(&SkippedPage {
        t,
        lang,
        title: t.skipped_title.into(),
        nav: "import",
        me: Some(me.0),
        flash,
        cards,
        total: db::imports::skipped_count(&s.db).await?,
    })
}

/// Make a draft of a skipped post right away: a title from the caption, the
/// caption as description and the post's photos. The chef adds the rest in
/// the form, which opens next.
pub async fn skipped_to_draft(
    State(s): State<AppState>,
    lang: Lang,
    me: Me,
    Path(id): Path<i64>,
) -> AppResult<Response> {
    me.chef()?;
    let t = lang.tr();
    let post = db::imports::skipped_post(&s.db, id)
        .await?
        .ok_or(AppError::NotFound)?;
    let title = title_from_caption(&post.caption).unwrap_or_else(|| {
        (t.untitled_post)(&post.posted_at.map(|ts| lang.day(ts)).unwrap_or_default())
    });
    let input = RecipeInput {
        title,
        description: post.caption.trim().to_string(),
        servings: db::settings::household(&s.db).await?.default_servings,
        tags: Vec::new(),
        status: Some(Status::Draft),
        ingredients: Vec::new(),
        steps: Vec::new(),
    };
    let rid = db::imports::to_draft(&s.db, id, &input)
        .await?
        .ok_or(AppError::NotFound)?;
    Ok(redirect_ok(
        &format!("/recipes/{rid}/edit"),
        t.draft_from_post,
    ))
}

pub async fn skipped_delete(
    State(s): State<AppState>,
    lang: Lang,
    me: Me,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> AppResult<Response> {
    me.chef()?;
    let files = db::imports::delete_post(&s.db, id)
        .await?
        .ok_or(AppError::NotFound)?;
    s.images.remove(&files).await;
    let msg = lang.tr().post_deleted;
    if headers.contains_key("hx-request") {
        Ok(Html("").into_response())
    } else {
        Ok(redirect_ok("/import/skipped", msg))
    }
}
