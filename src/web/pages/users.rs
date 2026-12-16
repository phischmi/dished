//! User management (chefs only): create, set password, change role,
//! deactivate.

use askama::Template;
use axum::{
    Form,
    extract::{Path, Query, State},
    response::Response,
};
use serde::Deserialize;

use super::{Flash, redirect_err, redirect_ok, render};
use crate::{
    app::AppState,
    auth::{self, Me},
    db::{
        self,
        users::{Role, User},
    },
    error::{AppError, AppResult},
    web::i18n::{Lang, Tr},
};

const BACK: &str = "/users";

#[derive(Template)]
#[template(path = "users.html")]
struct Page {
    t: &'static Tr,
    lang: Lang,
    title: String,
    nav: &'static str,
    me: Option<User>,
    flash: Flash,
    users: Vec<User>,
    min_len: usize,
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
        title: t.nav_users.into(),
        nav: "users",
        users: db::users::list(&s.db).await?,
        me: Some(me.0),
        flash,
        min_len: auth::MIN_LEN,
    })
}

#[derive(Debug, Deserialize)]
pub struct CreateForm {
    #[serde(default)]
    username: String,
    #[serde(default)]
    display_name: String,
    #[serde(default)]
    role: String,
    #[serde(default)]
    password: String,
}

pub async fn create(
    State(s): State<AppState>,
    lang: Lang,
    me: Me,
    Form(f): Form<CreateForm>,
) -> AppResult<Response> {
    me.chef()?;
    let t = lang.tr();
    let username = f.username.trim();
    if !db::users::valid_username(username) {
        return Ok(redirect_err(BACK, t.username_invalid));
    }
    if let Err(msg) = auth::check_new_password(&f.password, &f.password, lang) {
        return Ok(redirect_err(BACK, &msg));
    }
    let role = Role::from_code(&f.role).unwrap_or(Role::Guest);
    let display = match f.display_name.trim() {
        "" => username,
        d => d,
    };
    let hash = auth::hash_password(&f.password).await?;
    match db::users::create(&s.db, username, display, &hash, role).await {
        Ok(_) => Ok(redirect_ok(BACK, t.user_created)),
        Err(e) if e.is::<db::users::Taken>() => Ok(redirect_err(BACK, t.username_taken)),
        Err(e) => Err(e.into()),
    }
}

async fn target(s: &AppState, id: i64) -> AppResult<User> {
    db::users::get(&s.db, id).await?.ok_or(AppError::NotFound)
}

#[derive(Debug, Deserialize)]
pub struct UpdateForm {
    #[serde(default)]
    display_name: String,
    #[serde(default)]
    role: String,
}

/// Change name and role. Nobody demotes themselves, and the last active
/// chef stays a chef.
pub async fn update(
    State(s): State<AppState>,
    lang: Lang,
    me: Me,
    Path(id): Path<i64>,
    Form(f): Form<UpdateForm>,
) -> AppResult<Response> {
    me.chef()?;
    let t = lang.tr();
    let u = target(&s, id).await?;
    if let Some(role) = Role::from_code(&f.role)
        && role != u.role
    {
        if u.id == me.id {
            return Ok(redirect_err(BACK, t.not_yourself));
        }
        if role == Role::Guest && u.active && db::users::other_active_chefs(&s.db, u.id).await? == 0
        {
            return Ok(redirect_err(BACK, t.last_chef));
        }
        db::users::set_role(&s.db, id, role).await?;
    }
    let name = f.display_name.trim();
    if !name.is_empty() {
        db::users::set_display_name(&s.db, id, &name.chars().take(60).collect::<String>()).await?;
    }
    Ok(redirect_ok(BACK, t.user_saved))
}

#[derive(Debug, Deserialize)]
pub struct PasswordForm {
    #[serde(default)]
    password: String,
}

/// Set a new password; the user is signed out everywhere. An empty field
/// generates one, which is shown once.
pub async fn set_password(
    State(s): State<AppState>,
    lang: Lang,
    me: Me,
    Path(id): Path<i64>,
    Form(f): Form<PasswordForm>,
) -> AppResult<Response> {
    me.chef()?;
    let t = lang.tr();
    let u = target(&s, id).await?;
    let (pw, generated) = if f.password.is_empty() {
        (auth::random_password(), true)
    } else {
        (f.password.clone(), false)
    };
    if let Err(msg) = auth::check_new_password(&pw, &pw, lang) {
        return Ok(redirect_err(BACK, &msg));
    }
    auth::reset_password(&s.db, &u.username, &pw).await?;
    Ok(if generated {
        redirect_ok(BACK, &(t.password_was_reset)(&u.display_name, &pw))
    } else {
        redirect_ok(BACK, t.user_saved)
    })
}

#[derive(Debug, Deserialize)]
pub struct ActiveForm {
    #[serde(default)]
    active: String,
}

pub async fn set_active(
    State(s): State<AppState>,
    lang: Lang,
    me: Me,
    Path(id): Path<i64>,
    Form(f): Form<ActiveForm>,
) -> AppResult<Response> {
    me.chef()?;
    let t = lang.tr();
    let u = target(&s, id).await?;
    let active = f.active == "1";
    if !active {
        if u.id == me.id {
            return Ok(redirect_err(BACK, t.not_yourself));
        }
        if u.role == Role::Chef && db::users::other_active_chefs(&s.db, u.id).await? == 0 {
            return Ok(redirect_err(BACK, t.last_chef));
        }
    }
    db::users::set_active(&s.db, id, active).await?;
    Ok(redirect_ok(BACK, t.user_saved))
}
