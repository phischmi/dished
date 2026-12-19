//! Household settings and the Claude connection (chefs only).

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
        oauth::ClientUsage,
        settings::{Household, TRASH_DAYS, parse_staples},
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
    mcp_url: String,
    static_token: bool,
    clients: Vec<ClientUsage>,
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
        mcp_url: s.cfg.mcp_resource(),
        static_token: s.cfg.mcp_static_token.is_some(),
        clients: db::oauth::connected_clients(&s.db).await?,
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
    #[serde(default)]
    trash_days: String,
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
        trash_days: parse_num(&f.trash_days)
            .map(|v| v.round() as i64)
            .filter(|v| TRASH_DAYS.contains(v))
            .unwrap_or(old.trash_days),
    };
    db::settings::save_household(&s.db, &h).await?;
    Ok(redirect_ok("/settings", lang.tr().settings_saved))
}

#[derive(Debug, Deserialize)]
pub struct RevokeForm {
    #[serde(default)]
    client_id: String,
}

/// Disconnect an MCP client: all its tokens stop working.
pub async fn revoke_client(
    State(s): State<AppState>,
    lang: Lang,
    me: Me,
    Form(f): Form<RevokeForm>,
) -> AppResult<Response> {
    me.chef()?;
    db::oauth::revoke_client(&s.db, &f.client_id).await?;
    tracing::info!(client_id = %f.client_id, "OAuth client disconnected");
    Ok(redirect_ok("/settings#mcp", lang.tr().client_revoked))
}
