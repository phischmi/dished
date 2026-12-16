//! Household settings (chefs only).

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
    auth::Me,
    db::{
        self,
        settings::{Household, parse_staples},
        users::User,
    },
    error::AppResult,
    util::parse_num,
    web::i18n::{Lang, Tr},
};

#[derive(Template)]
#[template(path = "settings.html")]
struct Page {
    t: &'static Tr,
    lang: Lang,
    title: String,
    nav: &'static str,
    me: Option<User>,
    flash: Flash,
    h: Household,
}

pub async fn page(
    State(s): State<AppState>,
    lang: Lang,
    me: Me,
    Query(flash): Query<Flash>,
) -> AppResult<Response> {
    me.chef()?;
    let t = lang.tr();
    render(&Page {
        t,
        lang,
        title: t.nav_settings.into(),
        nav: "settings",
        h: db::settings::household(&s.db).await?,
        me: Some(me.0),
        flash,
    })
}

#[derive(Debug, Deserialize)]
pub struct SettingsForm {
    #[serde(default)]
    default_servings: String,
    #[serde(default)]
    staples: String,
}

pub async fn save(
    State(s): State<AppState>,
    lang: Lang,
    me: Me,
    Form(f): Form<SettingsForm>,
) -> AppResult<Response> {
    me.chef()?;
    let old = db::settings::household(&s.db).await?;
    let h = Household {
        default_servings: parse_num(&f.default_servings)
            .map(|v| v.round() as i64)
            .filter(|v| (1..=50).contains(v))
            .unwrap_or(old.default_servings),
        staples: parse_staples(&f.staples),
    };
    db::settings::save_household(&s.db, &h).await?;
    Ok(redirect_ok("/settings", lang.tr().settings_saved))
}
