//! One's own account: name, password, signed-in devices, appearance.

use askama::Template;
use axum::{
    Form,
    extract::{Query, State},
    response::Response,
};
use serde::Deserialize;

use super::{Flash, redirect_ok, render};
use crate::{
    app::AppState,
    auth::{self, Me},
    db::{self, users::User},
    error::AppResult,
    web::i18n::{Lang, Tr},
};

#[derive(Template)]
#[template(path = "account.html")]
struct Page {
    t: &'static Tr,
    lang: Lang,
    title: String,
    nav: &'static str,
    me: Option<User>,
    flash: Flash,
    user: User,
    sessions: i64,
    min_len: usize,
}

pub async fn page(
    State(s): State<AppState>,
    lang: Lang,
    me: Me,
    Query(flash): Query<Flash>,
) -> AppResult<Response> {
    let t = lang.tr();
    render(&Page {
        t,
        lang,
        title: t.nav_account.into(),
        nav: "account",
        sessions: db::ui_sessions::count_for_user(&s.db, me.id).await?,
        user: me.0.clone(),
        me: Some(me.0),
        flash,
        min_len: auth::MIN_LEN,
    })
}

#[derive(Debug, Deserialize)]
pub struct NameForm {
    #[serde(default)]
    display_name: String,
}

pub async fn save_name(
    State(s): State<AppState>,
    lang: Lang,
    me: Me,
    Form(f): Form<NameForm>,
) -> AppResult<Response> {
    let name: String = f.display_name.trim().chars().take(60).collect();
    if !name.is_empty() {
        db::users::set_display_name(&s.db, me.id, &name).await?;
    }
    Ok(redirect_ok("/account", lang.tr().name_saved))
}
