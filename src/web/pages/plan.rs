//! The week plan (Mon–Sun), adding recipes with recommendations, wishes and
//! the assistant's plan proposals. Everyone sees the plan; chefs change it.

use askama::Template;
use axum::{
    Form,
    extract::{Path, Query, State},
    response::Response,
};
use chrono::{Datelike, Duration, NaiveDate};
use serde::Deserialize;

use super::{Flash, redirect_err, redirect_ok, render};
use crate::{
    app::AppState,
    auth::Me,
    db::{
        self,
        plan::{Entry, WishGroup},
        recipes::{Card, Filter},
        users::User,
    },
    error::{AppError, AppResult},
    planning::{monday, parse_week, recommend, week_days},
    util::parse_num,
    web::{
        i18n::{Lang, Tr},
        views::today,
    },
};

fn ymd(d: NaiveDate) -> String {
    d.format("%Y-%m-%d").to_string()
}

fn plan_url(day: NaiveDate) -> String {
    format!("/plan?week={}", ymd(monday(day)))
}

pub struct EntryView {
    pub id: i64,
    pub recipe_id: i64,
    pub title: String,
    pub thumb: Option<String>,
    pub servings: String,
}

pub struct DayView {
    pub ymd: String,
    pub weekday: &'static str,
    pub date: String,
    pub today: bool,
    pub past: bool,
    pub entries: Vec<EntryView>,
}

#[derive(Template)]
#[template(path = "plan.html")]
struct WeekPage {
    t: &'static Tr,
    lang: Lang,
    title: String,
    nav: &'static str,
    me: Option<User>,
    flash: Flash,
    week: String,
    week_label: String,
    prev: String,
    next: String,
    this_week: bool,
    days: Vec<DayView>,
    /// The open proposal for the week: id and its banner text.
    proposal: Option<(i64, String)>,
    wishes: Vec<WishGroup>,
    my_id: i64,
}

#[derive(Debug, Deserialize)]
pub struct WeekQuery {
    week: Option<String>,
    #[serde(flatten)]
    flash: Flash,
}

fn entry_view(t: &Tr, e: &Entry, default_servings: i64) -> EntryView {
    EntryView {
        id: e.id,
        recipe_id: e.recipe_id,
        title: e.title.clone(),
        thumb: e.thumb.clone(),
        servings: (t.servings_count)(e.servings.unwrap_or(default_servings)),
    }
}

pub async fn week(
    State(s): State<AppState>,
    lang: Lang,
    me: Me,
    Query(q): Query<WeekQuery>,
) -> AppResult<Response> {
    let t = lang.tr();
    let today = today();
    let mon = q
        .week
        .as_deref()
        .and_then(parse_week)
        .unwrap_or_else(|| monday(today));
    let days = week_days(mon);
    let household = db::settings::household(&s.db).await?;
    let entries = db::plan::entries(&s.db, days[0], days[6]).await?;
    let day_views = days
        .iter()
        .map(|d| DayView {
            ymd: ymd(*d),
            weekday: lang.weekday(*d),
            date: d.format(t.format_day_month).to_string(),
            today: *d == today,
            past: *d < today,
            entries: entries
                .iter()
                .filter(|e| e.day == ymd(*d))
                .map(|e| entry_view(t, e, household.default_servings))
                .collect(),
        })
        .collect();
    let proposal = if me.is_chef() {
        db::plan::open_proposal(&s.db, mon)
            .await?
            .map(|p| (p.id, (t.proposal_open)(p.entries.len() as i64)))
    } else {
        None
    };
    render(&WeekPage {
        t,
        lang,
        title: t.nav_plan.into(),
        nav: "plan",
        my_id: me.id,
        me: Some(me.0),
        flash: q.flash,
        week: ymd(mon),
        week_label: (t.week_label)(
            mon.iso_week().week(),
            &days[0].format(t.format_day_month).to_string(),
            &days[6].format(t.format_day_month).to_string(),
        ),
        prev: ymd(mon - Duration::days(7)),
        next: ymd(mon + Duration::days(7)),
        this_week: mon == monday(today),
        days: day_views,
        proposal,
        wishes: db::plan::open_wishes(&s.db).await?,
    })
}

// ---------------------------------------------------------------------------
// Adding

pub struct RecView {
    pub recipe_id: i64,
    pub title: String,
    pub thumb: Option<String>,
    pub reasons: String,
}

#[derive(Template)]
#[template(path = "plan_add.html")]
struct AddPage {
    t: &'static Tr,
    lang: Lang,
    title: String,
    nav: &'static str,
    me: Option<User>,
    flash: Flash,
    day: String,
    day_label: String,
    back: String,
    q: String,
    recs: Vec<RecView>,
    results: Vec<Card>,
}

#[derive(Debug, Deserialize)]
pub struct AddQuery {
    day: Option<String>,
    #[serde(default)]
    q: String,
}

fn parse_day(s: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d").ok()
}

pub async fn add_page(
    State(s): State<AppState>,
    lang: Lang,
    me: Me,
    Query(q): Query<AddQuery>,
) -> AppResult<Response> {
    me.chef()?;
    let t = lang.tr();
    let day = q
        .day
        .as_deref()
        .and_then(parse_day)
        .ok_or_else(|| AppError::BadRequest("day".into()))?;
    let days = week_days(monday(day));
    let today = today();
    let week_entries = db::plan::entries(&s.db, days[0], days[6]).await?;
    let week_ids: Vec<i64> = week_entries.iter().map(|e| e.recipe_id).collect();
    let week_tags = db::plan::tags_between(&s.db, days[0], days[6]).await?;
    let candidates = db::plan::candidates(&s.db, today).await?;
    let thumbs = db::recipes::list(
        &s.db,
        &Filter {
            limit: 2000,
            ..Filter::default()
        },
    )
    .await?;
    let thumb = |id: i64| {
        thumbs
            .iter()
            .find(|c| c.id == id)
            .and_then(|c| c.thumb.clone())
    };
    let recs = recommend(&candidates, today, &week_ids, &week_tags)
        .into_iter()
        .take(8)
        .map(|r| RecView {
            thumb: thumb(r.recipe_id),
            recipe_id: r.recipe_id,
            title: r.title,
            reasons: r
                .reasons
                .iter()
                .map(|x| (t.reason)(x))
                .collect::<Vec<_>>()
                .join(" · "),
        })
        .collect();
    let results = if q.q.trim().is_empty() {
        Vec::new()
    } else {
        db::recipes::list(
            &s.db,
            &Filter {
                query: q.q.clone(),
                limit: 30,
                ..Filter::default()
            },
        )
        .await?
    };
    render(&AddPage {
        t,
        lang,
        title: t.plan_add.into(),
        nav: "plan",
        me: Some(me.0),
        flash: Flash::default(),
        day: ymd(day),
        day_label: format!("{}, {}", lang.weekday(day), lang.naive(day)),
        back: plan_url(day),
        q: q.q,
        recs,
        results,
    })
}

#[derive(Debug, Deserialize)]
pub struct AddForm {
    #[serde(default)]
    day: String,
    #[serde(default)]
    recipe_id: String,
    #[serde(default)]
    servings: String,
    /// Where to go afterwards (a local path).
    #[serde(default)]
    back: String,
}

fn local(back: &str, fallback: String) -> String {
    if back.starts_with('/') && !back.starts_with("//") {
        back.to_string()
    } else {
        fallback
    }
}

pub async fn add(
    State(s): State<AppState>,
    lang: Lang,
    me: Me,
    Form(f): Form<AddForm>,
) -> AppResult<Response> {
    me.chef()?;
    let t = lang.tr();
    let day = parse_day(&f.day).ok_or_else(|| AppError::BadRequest("day".into()))?;
    let id: i64 = f
        .recipe_id
        .parse()
        .map_err(|_| AppError::BadRequest("recipe_id".into()))?;
    let r = db::recipes::get(&s.db, id)
        .await?
        .ok_or(AppError::NotFound)?;
    if r.is_draft() {
        return Ok(redirect_err(&format!("/recipes/{id}"), t.plan_draft));
    }
    let servings = parse_num(&f.servings)
        .map(|v| v.round() as i64)
        .filter(|v| (1..=50).contains(v));
    db::plan::add(&s.db, day, id, servings, Some(me.id)).await?;
    Ok(redirect_ok(
        &local(&f.back, plan_url(day)),
        &(t.plan_added)(&r.title, &lang.weekday_date(day)),
    ))
}

pub async fn remove(
    State(s): State<AppState>,
    lang: Lang,
    me: Me,
    Path(id): Path<i64>,
) -> AppResult<Response> {
    me.chef()?;
    let day = db::plan::remove(&s.db, id)
        .await?
        .ok_or(AppError::NotFound)?;
    let back = parse_day(&day).map(plan_url).unwrap_or("/plan".into());
    Ok(redirect_ok(&back, lang.tr().plan_removed))
}

// ---------------------------------------------------------------------------
// Wishes

#[derive(Debug, Deserialize)]
pub struct BackForm {
    #[serde(default)]
    back: String,
}

pub async fn wish(
    State(s): State<AppState>,
    lang: Lang,
    me: Me,
    Path(id): Path<i64>,
    Form(f): Form<BackForm>,
) -> AppResult<Response> {
    let r = db::recipes::get(&s.db, id)
        .await?
        .ok_or(AppError::NotFound)?;
    if r.is_draft() {
        return Err(AppError::NotFound);
    }
    db::plan::wish(&s.db, id, me.id).await?;
    Ok(redirect_ok(
        &local(&f.back, format!("/recipes/{id}")),
        lang.tr().wish_added,
    ))
}

pub async fn unwish(
    State(s): State<AppState>,
    lang: Lang,
    me: Me,
    Path(id): Path<i64>,
    Form(f): Form<BackForm>,
) -> AppResult<Response> {
    db::plan::unwish(&s.db, id, me.id).await?;
    Ok(redirect_ok(
        &local(&f.back, format!("/recipes/{id}")),
        lang.tr().wish_withdrawn,
    ))
}

// ---------------------------------------------------------------------------
// Proposals

pub struct ProposalLine {
    pub day: String,
    pub recipe_id: i64,
    pub title: String,
    pub servings: String,
    pub reason: String,
    /// Already planned on that day (the line will be skipped).
    pub taken: Vec<String>,
}

#[derive(Template)]
#[template(path = "proposal.html")]
struct ProposalPage {
    t: &'static Tr,
    lang: Lang,
    title: String,
    nav: &'static str,
    me: Option<User>,
    flash: Flash,
    id: i64,
    open: bool,
    note: String,
    week_url: String,
    lines: Vec<ProposalLine>,
}

pub async fn proposal(
    State(s): State<AppState>,
    lang: Lang,
    me: Me,
    Path(id): Path<i64>,
    Query(flash): Query<Flash>,
) -> AppResult<Response> {
    me.chef()?;
    let t = lang.tr();
    let p = db::plan::proposal(&s.db, id)
        .await?
        .ok_or(AppError::NotFound)?;
    let days = week_days(p.week);
    let existing = db::plan::entries(&s.db, days[0], days[6]).await?;
    let household = db::settings::household(&s.db).await?;
    let mut lines = Vec::new();
    for e in &p.entries {
        let title = db::recipes::get(&s.db, e.recipe_id)
            .await?
            .map(|r| r.title)
            .unwrap_or_else(|| "–".into());
        lines.push(ProposalLine {
            day: lang.weekday_date(e.day),
            recipe_id: e.recipe_id,
            title,
            servings: (t.servings_count)(e.servings.unwrap_or(household.default_servings)),
            reason: e.reason.clone(),
            taken: existing
                .iter()
                .filter(|x| x.day == ymd(e.day))
                .map(|x| x.title.clone())
                .collect(),
        });
    }
    render(&ProposalPage {
        t,
        lang,
        title: t.proposal_title.into(),
        nav: "plan",
        me: Some(me.0),
        flash,
        id,
        open: p.status == "open",
        note: p.note.clone(),
        week_url: plan_url(p.week),
        lines,
    })
}

/// Accept: every proposed meal goes into the plan, except on days that got
/// planned meanwhile.
pub async fn accept(
    State(s): State<AppState>,
    lang: Lang,
    me: Me,
    Path(id): Path<i64>,
) -> AppResult<Response> {
    me.chef()?;
    let t = lang.tr();
    let p = db::plan::proposal(&s.db, id)
        .await?
        .ok_or(AppError::NotFound)?;
    if !db::plan::decide(&s.db, id, true, me.id).await? {
        return Ok(redirect_err(&plan_url(p.week), t.proposal_closed));
    }
    let days = week_days(p.week);
    let existing = db::plan::entries(&s.db, days[0], days[6]).await?;
    let (mut added, mut skipped) = (0, 0);
    for e in &p.entries {
        let taken = existing.iter().any(|x| x.day == ymd(e.day));
        let usable = db::recipes::get(&s.db, e.recipe_id)
            .await?
            .is_some_and(|r| !r.is_draft());
        if taken || !usable {
            skipped += 1;
            continue;
        }
        db::plan::add(&s.db, e.day, e.recipe_id, e.servings, Some(me.id)).await?;
        added += 1;
    }
    Ok(redirect_ok(
        &plan_url(p.week),
        &(t.proposal_accepted)(added, skipped),
    ))
}

pub async fn reject(
    State(s): State<AppState>,
    lang: Lang,
    me: Me,
    Path(id): Path<i64>,
) -> AppResult<Response> {
    me.chef()?;
    let p = db::plan::proposal(&s.db, id)
        .await?
        .ok_or(AppError::NotFound)?;
    db::plan::decide(&s.db, id, false, me.id).await?;
    Ok(redirect_ok(&plan_url(p.week), lang.tr().proposal_rejected))
}

/// Used by the recipe page: the next two weeks to choose a day from.
pub fn day_choices(lang: Lang, from: NaiveDate) -> Vec<(String, String)> {
    (0..14)
        .map(|i| {
            let d = from + Duration::days(i);
            (ymd(d), lang.weekday_date(d))
        })
        .collect()
}
