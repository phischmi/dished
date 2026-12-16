//! The shopping list: grouped by shop section, big tap targets, pantry items
//! in a folded section, manual items, and live updates for everyone who has
//! the page open (server-sent events).

use std::{convert::Infallible, time::Duration};

use askama::Template;
use axum::{
    Form,
    extract::{Path, Query, State},
    http::HeaderMap,
    response::{
        Html, IntoResponse, Response,
        sse::{Event, KeepAlive, Sse},
    },
};
use futures_util::{Stream, stream};
use serde::Deserialize;

use super::{Flash, redirect_err, redirect_ok, render};
use crate::{
    app::AppState,
    auth::Me,
    db::{self, shopping::ItemRow, users::User},
    error::{AppError, AppResult},
    planning::{monday, parse_week, week_days},
    shopping,
    units::{Category, guess_category, parse_line},
    web::{
        i18n::{Lang, Tr},
        views::{amount_text, today},
    },
};

pub struct ItemView {
    pub id: i64,
    pub amount: String,
    pub name: String,
    pub note: String,
    pub sources: String,
    pub checked: bool,
    pub manual: bool,
}

pub struct Group {
    pub name: &'static str,
    pub items: Vec<ItemView>,
    pub open: usize,
}

fn item_view(t: &Tr, i: &ItemRow) -> ItemView {
    ItemView {
        id: i.id,
        amount: amount_text(t, i.quantity, i.unit()),
        name: i.name.clone(),
        note: i.note.clone(),
        sources: i.sources.clone(),
        checked: i.checked,
        manual: i.manual(),
    }
}

#[derive(Template)]
#[template(path = "_shopping_list.html")]
struct ListFragment {
    t: &'static Tr,
    groups: Vec<Group>,
    pantry: Vec<ItemView>,
    checked_manual: usize,
    empty: bool,
}

#[derive(Template)]
#[template(path = "_shopping_item.html")]
struct ItemFragment {
    t: &'static Tr,
    i: ItemView,
}

async fn list_fragment(s: &AppState, t: &'static Tr) -> AppResult<ListFragment> {
    let items = db::shopping::list(&s.db).await?;
    let mut groups: Vec<Group> = Category::ALL
        .iter()
        .map(|c| Group {
            name: (t.category_name)(*c),
            items: Vec::new(),
            open: 0,
        })
        .collect();
    let mut pantry = Vec::new();
    for i in &items {
        if i.is_staple && !i.manual() {
            pantry.push(item_view(t, i));
            continue;
        }
        let idx = Category::ALL
            .iter()
            .position(|c| *c == i.category())
            .unwrap_or(Category::ALL.len() - 1);
        groups[idx].open += usize::from(!i.checked);
        groups[idx].items.push(item_view(t, i));
    }
    groups.retain(|g| !g.items.is_empty());
    Ok(ListFragment {
        t,
        empty: items.is_empty(),
        checked_manual: items.iter().filter(|i| i.checked && i.manual()).count(),
        groups,
        pantry,
    })
}

#[derive(Template)]
#[template(path = "shopping.html")]
struct Page {
    t: &'static Tr,
    lang: Lang,
    title: String,
    nav: &'static str,
    me: Option<User>,
    flash: Flash,
    list: ListFragment,
    range: String,
    this_week: String,
    next_week: String,
}

pub async fn page(
    State(s): State<AppState>,
    lang: Lang,
    me: Me,
    Query(flash): Query<Flash>,
) -> AppResult<Response> {
    let t = lang.tr();
    let range = match shopping::range(&s.db).await? {
        Some((a, b)) => (t.shopping_range)(&lang.weekday_date(a), &lang.weekday_date(b)),
        None => String::new(),
    };
    let mon = monday(today());
    render(&Page {
        t,
        lang,
        title: t.nav_shopping.into(),
        nav: "shopping",
        me: Some(me.0),
        flash,
        list: list_fragment(&s, t).await?,
        range,
        this_week: mon.format("%Y-%m-%d").to_string(),
        next_week: (mon + chrono::Duration::days(7))
            .format("%Y-%m-%d")
            .to_string(),
    })
}

/// `GET /shopping/list`: the list alone, reloaded on every change.
pub async fn list(State(s): State<AppState>, lang: Lang, _me: Me) -> AppResult<Response> {
    Ok(Html(list_fragment(&s, lang.tr()).await?.render()?).into_response())
}

/// `GET /shopping/events`: a `changed` event whenever the list changes.
pub async fn events(
    State(s): State<AppState>,
    _me: Me,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let rx = s.shopping.subscribe();
    let stream = stream::unfold(rx, |mut rx| async move {
        rx.changed().await.ok()?;
        rx.borrow_and_update();
        // Coalesce bursts (several taps in a row).
        tokio::time::sleep(Duration::from_millis(250)).await;
        Some((Ok(Event::default().event("changed").data("1")), rx))
    });
    Sse::new(stream).keep_alive(KeepAlive::default())
}

fn changed(s: &AppState) {
    s.shopping.notify();
    let db = s.db.clone();
    let target = s.shopping_export.clone();
    if target.is_some() {
        tokio::spawn(async move { shopping::export(&db, target.as_ref()).await });
    }
}

#[derive(Debug, Deserialize)]
pub struct AddForm {
    #[serde(default)]
    text: String,
}

/// Add manual items: one per line, "2 l Milch" or just "Kaffee".
pub async fn add(
    State(s): State<AppState>,
    lang: Lang,
    me: Me,
    headers: HeaderMap,
    Form(f): Form<AddForm>,
) -> AppResult<Response> {
    let t = lang.tr();
    let mut n = 0;
    for line in f.text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let line: String = line.chars().take(200).collect();
        let (name, quantity, unit, note) = match parse_line(&line) {
            Some(p) => (p.name, p.quantity, p.unit, p.note),
            None => (line.clone(), None, crate::units::Unit::None, String::new()),
        };
        db::shopping::add_manual(
            &s.db,
            &db::shopping::Manual {
                category: guess_category(&name),
                name: &name,
                quantity,
                unit,
                note: &note,
            },
            me.id,
        )
        .await?;
        n += 1;
    }
    if n == 0 {
        return Ok(redirect_err("/shopping", t.shopping_add_empty));
    }
    changed(&s);
    if headers.contains_key("hx-request") {
        return Ok(Html(list_fragment(&s, t).await?.render()?).into_response());
    }
    Ok(redirect_ok("/shopping", &(t.shopping_added)(n)))
}

pub async fn toggle(
    State(s): State<AppState>,
    lang: Lang,
    _me: Me,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> AppResult<Response> {
    let item = db::shopping::toggle(&s.db, id)
        .await?
        .ok_or(AppError::NotFound)?;
    changed(&s);
    if headers.contains_key("hx-request") {
        let t = lang.tr();
        return Ok(Html(
            ItemFragment {
                t,
                i: item_view(t, &item),
            }
            .render()?,
        )
        .into_response());
    }
    Ok(axum::response::Redirect::to("/shopping").into_response())
}

pub async fn delete(
    State(s): State<AppState>,
    _me: Me,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> AppResult<Response> {
    if !db::shopping::delete_manual(&s.db, id).await? {
        return Err(AppError::NotFound);
    }
    changed(&s);
    if headers.contains_key("hx-request") {
        return Ok(Html("").into_response());
    }
    Ok(axum::response::Redirect::to("/shopping").into_response())
}

pub async fn clear(State(s): State<AppState>, lang: Lang, _me: Me) -> AppResult<Response> {
    db::shopping::clear_checked(&s.db).await?;
    changed(&s);
    Ok(redirect_ok("/shopping", lang.tr().shopping_cleared))
}

#[derive(Debug, Deserialize)]
pub struct GenerateForm {
    #[serde(default)]
    week: String,
    /// Only the days from today on (for a list made mid-week).
    #[serde(default)]
    from_today: Option<String>,
}

/// Make the list from a week of the plan. Chefs only.
pub async fn generate(
    State(s): State<AppState>,
    lang: Lang,
    me: Me,
    Form(f): Form<GenerateForm>,
) -> AppResult<Response> {
    me.chef()?;
    let t = lang.tr();
    let mon = parse_week(&f.week).unwrap_or_else(|| monday(today()));
    let days = week_days(mon);
    let from = if f.from_today.is_some() {
        days[0].max(today()).min(days[6])
    } else {
        days[0]
    };
    let meals = shopping::generate(&s.db, from, days[6]).await?;
    changed(&s);
    if meals == 0 {
        return Ok(redirect_err("/shopping", t.shopping_nothing_planned));
    }
    Ok(redirect_ok(
        "/shopping",
        &(t.shopping_generated)(meals as i64),
    ))
}
