//! Recipe library: list, detail with servings scaler, form, photos.

use askama::Template;
use axum::{
    extract::{Multipart, Path, Query, State},
    response::{IntoResponse, Redirect, Response},
};
use serde::Deserialize;

use super::{Fields, Flash, redirect_err, redirect_ok, render};
use crate::{
    app::AppState,
    auth::Me,
    db::{
        self,
        recipes::{Card, Full, Ingredient, Origin, RecipeInput, Status, clean_tags},
        settings::Household,
        users::User,
    },
    error::{AppError, AppResult},
    units::{Category, Unit, guess_category, is_staple, parse_line},
    util::{num, parse_num},
    web::{
        i18n::{Lang, Tr},
        views::{IngredientLine, ingredient_lines, today},
    },
};

/// Extra empty ingredient rows in the form (more via "Add row").
const EMPTY_ROWS: usize = 3;
const MAX_SERVINGS: i64 = 50;

// ---------------------------------------------------------------------------
// List

#[derive(Template)]
#[template(path = "recipes.html")]
struct ListPage {
    t: &'static Tr,
    lang: Lang,
    title: String,
    nav: &'static str,
    me: Option<User>,
    flash: Flash,
    cards: Vec<Card>,
    q: String,
    tag: String,
    tags: Vec<(String, i64)>,
    drafts: bool,
    total: i64,
    /// Select mode: cards are checkboxes for the bulk actions.
    select: bool,
    draft_count: i64,
    trash_count: i64,
    /// This list's URL (without select mode), to come back to.
    here: String,
}

impl ListPage {
    /// Chefs open a draft straight in the form, which leads back here.
    fn card_href(&self, c: &Card) -> String {
        if c.status == "draft" && self.me.as_ref().is_some_and(User::is_chef) {
            format!("/recipes/{}/edit?{}", c.id, Queue::back_only(&self.here))
        } else {
            format!("/recipes/{}", c.id)
        }
    }

    fn queue_href(&self) -> String {
        format!("/recipes/queue?{}", Queue::back_only(&self.here))
    }

    fn select_href(&self) -> String {
        let sep = if self.here.contains('?') { '&' } else { '?' };
        format!("{}{sep}select=1", self.here)
    }
}

#[derive(Debug, Default, Deserialize)]
pub struct ListQuery {
    #[serde(default)]
    q: String,
    #[serde(default)]
    tag: String,
    #[serde(default)]
    drafts: Option<String>,
    #[serde(default)]
    select: Option<String>,
    #[serde(flatten)]
    flash: Flash,
}

pub async fn list(
    State(s): State<AppState>,
    lang: Lang,
    me: Me,
    Query(q): Query<ListQuery>,
) -> AppResult<Response> {
    let drafts = me.is_chef() && q.drafts.is_some();
    let tag = q.tag.trim().to_lowercase();
    let cards = db::recipes::list(
        &s.db,
        &db::recipes::Filter {
            query: q.q.clone(),
            tag: (!tag.is_empty()).then(|| tag.clone()),
            drafts,
            limit: 0,
        },
    )
    .await?;
    let t = lang.tr();
    // The serializer is not Send, so it must not live across an await.
    let here = {
        let mut here = url::form_urlencoded::Serializer::new(String::new());
        if !q.q.is_empty() {
            here.append_pair("q", &q.q);
        }
        if !tag.is_empty() {
            here.append_pair("tag", &tag);
        }
        if drafts {
            here.append_pair("drafts", "1");
        }
        here.finish()
    };
    render(&ListPage {
        t,
        lang,
        title: t.nav_recipes.into(),
        nav: "recipes",
        total: db::recipes::count(&s.db, drafts).await?,
        tags: db::recipes::tag_counts(&s.db).await?,
        select: me.is_chef() && q.select.is_some(),
        draft_count: if me.is_chef() {
            db::recipes::draft_count(&s.db).await?
        } else {
            0
        },
        trash_count: if me.is_chef() {
            db::recipes::trash_count(&s.db).await?
        } else {
            0
        },
        here: if here.is_empty() {
            "/recipes".into()
        } else {
            format!("/recipes?{here}")
        },
        me: Some(me.0),
        flash: q.flash,
        cards,
        q: q.q,
        tag,
        drafts,
    })
}

// ---------------------------------------------------------------------------
// Detail

#[derive(Template)]
#[template(path = "recipe.html")]
struct DetailPage {
    t: &'static Tr,
    lang: Lang,
    title: String,
    nav: &'static str,
    me: Option<User>,
    flash: Flash,
    r: Full,
    scaler: Scaler,
    steps: Vec<String>,
    plan: PlanBox,
}

/// What the plan knows about a recipe: when it was last cooked, when it is
/// planned next, who wishes it.
struct PlanBox {
    last_cooked: String,
    upcoming: String,
    wished_by: String,
    mine: bool,
    days: Vec<(String, String)>,
    default_servings: i64,
}

/// The ingredient list with its servings stepper (also an htmx fragment).
#[derive(Template)]
#[template(path = "_ingredients.html")]
struct Scaler {
    t: &'static Tr,
    id: i64,
    servings: i64,
    lines: Vec<IngredientLine>,
}

impl Scaler {
    fn new(t: &'static Tr, r: &Full, servings: i64) -> Scaler {
        let servings = servings.clamp(1, MAX_SERVINGS);
        Scaler {
            t,
            id: r.recipe.id,
            servings,
            lines: ingredient_lines(t, &r.ingredients, r.recipe.servings, servings),
        }
    }
}

/// A recipe as the user may see it: guests never see drafts.
async fn visible(s: &AppState, me: &Me, id: i64) -> AppResult<Full> {
    let r = db::recipes::full(&s.db, id)
        .await?
        .ok_or(AppError::NotFound)?;
    if r.recipe.is_draft() && !me.is_chef() {
        return Err(AppError::NotFound);
    }
    Ok(r)
}

#[derive(Debug, Deserialize)]
pub struct DetailQuery {
    servings: Option<String>,
    #[serde(flatten)]
    flash: Flash,
}

/// Servings from a query parameter, if it is a usable number.
fn servings_param(v: Option<&str>) -> Option<i64> {
    v.and_then(parse_num).map(|v| v.round() as i64)
}

/// The recipe page. Ingredients are shown for the household's usual
/// servings (or `?servings=N`, the scaler's fallback without JavaScript).
pub async fn detail(
    State(s): State<AppState>,
    lang: Lang,
    me: Me,
    Path(id): Path<i64>,
    Query(q): Query<DetailQuery>,
) -> AppResult<Response> {
    let r = visible(&s, &me, id).await?;
    let t = lang.tr();
    let household = db::settings::household(&s.db).await?;
    let servings = servings_param(q.servings.as_deref()).unwrap_or(household.default_servings);
    let today = today();
    let (wished, mine) = db::plan::wishes_for(&s.db, id, me.id).await?;
    let plan = PlanBox {
        last_cooked: match db::plan::last_cooked(&s.db, id, today.pred_opt().unwrap_or(today))
            .await?
        {
            Some(d) => (t.last_cooked)(&lang.weekday_date(d)),
            None => t.never_cooked.into(),
        },
        upcoming: db::plan::upcoming(&s.db, id, today)
            .await?
            .into_iter()
            .map(|d| lang.weekday_date(d))
            .collect::<Vec<_>>()
            .join(", "),
        wished_by: wished.join(", "),
        mine,
        days: super::plan::day_choices(lang, today),
        default_servings: household.default_servings,
    };
    render(&DetailPage {
        plan,
        t,
        lang,
        title: r.recipe.title.clone(),
        nav: "recipes",
        me: Some(me.0),
        flash: q.flash,
        scaler: Scaler::new(t, &r, servings),
        steps: r.steps.clone(),
        r,
    })
}

#[derive(Debug, Deserialize)]
pub struct ServingsQuery {
    servings: Option<String>,
}

/// `GET /recipes/{id}/ingredients?servings=N`: the scaled ingredient list.
pub async fn ingredients_fragment(
    State(s): State<AppState>,
    lang: Lang,
    me: Me,
    Path(id): Path<i64>,
    Query(q): Query<ServingsQuery>,
) -> AppResult<Response> {
    let r = visible(&s, &me, id).await?;
    let servings = servings_param(q.servings.as_deref()).unwrap_or(r.recipe.servings);
    render(&Scaler::new(lang.tr(), &r, servings))
}

// ---------------------------------------------------------------------------
// Form

/// One option of a drop-down.
pub struct Opt {
    pub code: &'static str,
    pub label: &'static str,
    pub selected: bool,
}

pub struct Row {
    pub index: usize,
    pub qty: String,
    pub name: String,
    pub note: String,
    pub staple: bool,
    pub units: Vec<Opt>,
    pub categories: Vec<Opt>,
}

fn row(t: &Tr, index: usize, i: Option<&Ingredient>) -> Row {
    let unit = i.map(|i| i.unit).unwrap_or(Unit::None);
    let cat = i.map(|i| i.category).unwrap_or(Category::Other);
    Row {
        index,
        qty: i.and_then(|i| i.quantity).map(num).unwrap_or_default(),
        name: i.map(|i| i.name.clone()).unwrap_or_default(),
        note: i.map(|i| i.note.clone()).unwrap_or_default(),
        staple: i.is_some_and(|i| i.is_staple),
        units: Unit::ALL
            .iter()
            .map(|u| Opt {
                code: u.code(),
                label: (t.unit_name)(*u),
                selected: *u == unit,
            })
            .collect(),
        categories: Category::ALL
            .iter()
            .map(|c| Opt {
                code: c.code(),
                label: (t.category_name)(*c),
                selected: *c == cat,
            })
            .collect(),
    }
}

/// Values of the recipe form, as shown again after an error.
pub struct FormValues {
    pub title: String,
    pub description: String,
    pub servings: i64,
    pub tags: String,
    pub draft: bool,
    pub steps: String,
    pub rows: Vec<Row>,
}

impl FormValues {
    fn new(t: &Tr, input: &RecipeInput, draft: bool) -> FormValues {
        let n = input.ingredients.len();
        FormValues {
            title: input.title.clone(),
            description: input.description.clone(),
            servings: input.servings,
            tags: input.tags.join(", "),
            draft,
            steps: input.steps.join("\n"),
            rows: (0..n + EMPTY_ROWS)
                .map(|i| row(t, i, input.ingredients.get(i)))
                .collect(),
        }
    }
}

#[derive(Template)]
#[template(path = "recipe_form.html")]
struct FormPage {
    t: &'static Tr,
    lang: Lang,
    title: String,
    nav: &'static str,
    me: Option<User>,
    flash: Flash,
    id: Option<i64>,
    f: FormValues,
    error: Option<String>,
    images: Vec<db::recipes::Image>,
    /// An empty row for "Add row" (cloned by app.js).
    template_row: Row,
    queue: Queue,
}

impl FormPage {
    /// Where the recipe form posts to.
    fn action(&self) -> String {
        match self.id {
            Some(id) => format!("/recipes/{id}{}", self.queue.suffix()),
            None => "/recipes".into(),
        }
    }

    /// Cancel / stop: back to where the chef came from.
    fn leave_href(&self) -> String {
        match (self.id, self.queue.is_empty()) {
            (Some(id), true) => format!("/recipes/{id}"),
            (None, true) => "/recipes".into(),
            _ => self.queue.back().into(),
        }
    }

    fn progress(&self) -> String {
        (self.t.queue_progress)(self.queue.pos, self.queue.of)
    }

    fn skip_href(&self) -> String {
        self.queue
            .next()
            .unwrap_or_else(|| self.queue.back().into())
    }
}

// ---------------------------------------------------------------------------
// Working through several recipes

/// Most recipes one queue holds (the ids travel in the URL).
const MAX_QUEUE: usize = 100;

/// Recipes the chef edits one after another: the ids still to come, the
/// position of the current one, and the page to return to. It travels in
/// the query string of the form, so it survives saving and photo uploads.
#[derive(Debug, Default, Clone)]
pub struct Queue {
    rest: Vec<i64>,
    pos: i64,
    of: i64,
    back: String,
}

/// The query string of the recipe form; all strings, because `Flash` is
/// flattened in.
#[derive(Debug, Default, Deserialize)]
pub struct QueueQuery {
    #[serde(default)]
    queue: String,
    #[serde(default)]
    pos: String,
    #[serde(default)]
    of: String,
    #[serde(default)]
    back: String,
    #[serde(flatten)]
    flash: Flash,
}

/// A local path to return to; anything else falls back to the list.
fn safe_back(back: &str) -> String {
    if back.starts_with('/') && !back.starts_with("//") && !back.contains('\\') {
        back.to_string()
    } else {
        String::new()
    }
}

impl Queue {
    fn from_query(q: &QueueQuery) -> Queue {
        let rest: Vec<i64> = q
            .queue
            .split(',')
            .filter_map(|v| v.trim().parse().ok())
            .take(MAX_QUEUE)
            .collect();
        let of = q.of.parse().unwrap_or(0).clamp(0, MAX_QUEUE as i64);
        Queue {
            pos: q.pos.parse().unwrap_or(1).clamp(1, of.max(1)),
            of,
            rest,
            back: safe_back(&q.back),
        }
    }

    /// A queue over `ids`; the first one is the current recipe.
    fn start(ids: &[i64], back: &str) -> Option<(i64, Queue)> {
        let ids = &ids[..ids.len().min(MAX_QUEUE)];
        let (first, rest) = ids.split_first()?;
        Some((
            *first,
            Queue {
                rest: rest.to_vec(),
                pos: 1,
                of: ids.len() as i64,
                back: safe_back(back),
            },
        ))
    }

    /// Only a way back (a single recipe opened from a list).
    fn back_only(back: &str) -> String {
        url::form_urlencoded::Serializer::new(String::new())
            .append_pair("back", back)
            .finish()
    }

    /// No queue and no way back: the plain form.
    fn is_empty(&self) -> bool {
        self.of == 0 && self.back.is_empty()
    }

    fn active(&self) -> bool {
        self.of > 0
    }

    fn back(&self) -> &str {
        if self.back.is_empty() {
            "/recipes"
        } else {
            &self.back
        }
    }

    fn query(&self) -> String {
        let mut q = url::form_urlencoded::Serializer::new(String::new());
        if self.active() {
            let rest: Vec<String> = self.rest.iter().map(i64::to_string).collect();
            q.append_pair("queue", &rest.join(","))
                .append_pair("pos", &self.pos.to_string())
                .append_pair("of", &self.of.to_string());
        }
        if !self.back.is_empty() {
            q.append_pair("back", &self.back);
        }
        q.finish()
    }

    /// `?…` to append to a URL, or nothing.
    fn suffix(&self) -> String {
        if self.is_empty() {
            String::new()
        } else {
            format!("?{}", self.query())
        }
    }

    /// The form of the given recipe with this queue.
    fn edit_url(&self, id: i64) -> String {
        format!("/recipes/{id}/edit{}", self.suffix())
    }

    /// The form of the next recipe, if there is one.
    fn next(&self) -> Option<String> {
        let (next, rest) = self.rest.split_first()?;
        let q = Queue {
            rest: rest.to_vec(),
            pos: self.pos + 1,
            of: self.of,
            back: self.back.clone(),
        };
        Some(q.edit_url(*next))
    }

    /// After the current recipe is done (saved or deleted): the next form
    /// with `msg`, or the way back with `last` at the end of a queue.
    fn advance(&self, msg: &str, last: &str) -> Response {
        match self.next() {
            Some(next) => redirect_ok(&next, msg),
            None if self.active() => redirect_ok(self.back(), last),
            None => redirect_ok(self.back(), msg),
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn form_page(
    t: &'static Tr,
    lang: Lang,
    me: Me,
    id: Option<i64>,
    f: FormValues,
    error: Option<String>,
    images: Vec<db::recipes::Image>,
    flash: Flash,
    queue: Queue,
) -> AppResult<Response> {
    render(&FormPage {
        t,
        lang,
        title: if id.is_some() {
            t.recipe_edit
        } else {
            t.recipe_new
        }
        .into(),
        nav: "recipes",
        me: Some(me.0),
        flash,
        id,
        f,
        error,
        images,
        template_row: row(t, usize::MAX, None),
        queue,
    })
}

pub async fn new_form(State(s): State<AppState>, lang: Lang, me: Me) -> AppResult<Response> {
    me.chef()?;
    let h = db::settings::household(&s.db).await?;
    let input = RecipeInput {
        servings: h.default_servings,
        ..Default::default()
    };
    let t = lang.tr();
    form_page(
        t,
        lang,
        me,
        None,
        FormValues::new(t, &input, false),
        None,
        vec![],
        Flash::default(),
        Queue::default(),
    )
}

pub async fn edit_form(
    State(s): State<AppState>,
    lang: Lang,
    me: Me,
    Path(id): Path<i64>,
    Query(q): Query<QueueQuery>,
) -> AppResult<Response> {
    me.chef()?;
    let queue = Queue::from_query(&q);
    let Some(r) = db::recipes::full(&s.db, id).await? else {
        // Deleted in the meantime: go on with the next one.
        if queue.active() {
            return Ok(match queue.next() {
                Some(next) => Redirect::to(&next).into_response(),
                None => Redirect::to(queue.back()).into_response(),
            });
        }
        return Err(AppError::NotFound);
    };
    let input = RecipeInput {
        title: r.recipe.title.clone(),
        description: r.recipe.description.clone(),
        servings: r.recipe.servings,
        tags: r.tags.clone(),
        status: None,
        ingredients: r.ingredients.clone(),
        steps: r.steps.clone(),
    };
    let t = lang.tr();
    form_page(
        t,
        lang,
        me,
        Some(id),
        FormValues::new(t, &input, r.recipe.is_draft()),
        None,
        r.images,
        q.flash,
        queue,
    )
}

/// Remove "1." / "2)" numbering a pasted step list brings along.
fn strip_numbering(s: &str) -> &str {
    let t = s.trim_start();
    let digits = t.chars().take_while(|c| c.is_ascii_digit()).count();
    if digits > 0 && digits < 3 {
        let rest = &t[digits..];
        if let Some(r) = rest.strip_prefix(['.', ')', ':']) {
            return r.trim_start();
        }
    }
    t
}

/// Read the recipe form. Rows `ing_*_{i}` come first, then lines pasted
/// into `ing_text`. Rows without a name are dropped.
pub fn parse_form(f: &Fields, household: &Household) -> RecipeInput {
    let mut indices: Vec<usize> = f
        .text
        .iter()
        .filter_map(|(k, _)| k.strip_prefix("ing_name_")?.parse().ok())
        .collect();
    indices.sort_unstable();
    indices.dedup();
    let mut ingredients = Vec::new();
    for i in indices {
        let name = f.get(&format!("ing_name_{i}"));
        if name.is_empty() {
            continue;
        }
        ingredients.push(Ingredient {
            quantity: parse_num(f.get(&format!("ing_qty_{i}"))).filter(|q| *q >= 0.0),
            unit: Unit::from_code(f.get(&format!("ing_unit_{i}"))).unwrap_or(Unit::None),
            name: name.chars().take(120).collect(),
            note: f.get(&format!("ing_note_{i}")).chars().take(200).collect(),
            category: Category::from_code(f.get(&format!("ing_cat_{i}")))
                .unwrap_or_else(|| guess_category(name)),
            is_staple: !f.get(&format!("ing_staple_{i}")).is_empty(),
        });
    }
    for line in f.get("ing_text").lines() {
        if let Some(p) = parse_line(line) {
            ingredients.push(Ingredient {
                category: guess_category(&p.name),
                is_staple: is_staple(&p.name, &household.staples),
                quantity: p.quantity,
                unit: p.unit,
                name: p.name,
                note: p.note,
            });
        }
    }
    RecipeInput {
        title: f.get("title").chars().take(200).collect(),
        description: f.get("description").to_string(),
        servings: parse_num(f.get("servings"))
            .map(|v| v.round() as i64)
            .filter(|v| (1..=MAX_SERVINGS).contains(v))
            .unwrap_or(household.default_servings),
        tags: clean_tags([f.get("tags")]),
        status: Some(if f.get("status") == "draft" {
            Status::Draft
        } else {
            Status::Published
        }),
        ingredients,
        steps: f
            .get("steps")
            .lines()
            .map(strip_numbering)
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(str::to_string)
            .collect(),
    }
}

/// Store uploaded photos; returns how many were saved and whether any was rejected.
async fn store_photos(s: &AppState, id: i64, photos: Vec<Vec<u8>>) -> AppResult<(i64, bool)> {
    let mut saved = 0;
    let mut rejected = false;
    for p in photos {
        match s.images.save(p).await {
            Ok(stored) => {
                db::recipes::add_image(&s.db, id, &stored).await?;
                saved += 1;
            }
            Err(e) => {
                tracing::warn!(error = %e, "photo rejected");
                rejected = true;
            }
        }
    }
    Ok((saved, rejected))
}

pub async fn create(
    State(s): State<AppState>,
    lang: Lang,
    me: Me,
    m: Multipart,
) -> AppResult<Response> {
    me.chef()?;
    save(s, lang, me, None, Queue::default(), m).await
}

pub async fn update(
    State(s): State<AppState>,
    lang: Lang,
    me: Me,
    Path(id): Path<i64>,
    Query(q): Query<QueueQuery>,
    m: Multipart,
) -> AppResult<Response> {
    me.chef()?;
    db::recipes::get(&s.db, id)
        .await?
        .ok_or(AppError::NotFound)?;
    save(s, lang, me, Some(id), Queue::from_query(&q), m).await
}

async fn save(
    s: AppState,
    lang: Lang,
    me: Me,
    id: Option<i64>,
    queue: Queue,
    m: Multipart,
) -> AppResult<Response> {
    let t = lang.tr();
    let f = Fields::read(m).await?;
    let household = db::settings::household(&s.db).await?;
    let input = parse_form(&f, &household);
    if input.title.is_empty() {
        let images = match id {
            Some(id) => db::recipes::images(&s.db, id).await?,
            None => vec![],
        };
        let draft = input.status == Some(Status::Draft);
        return form_page(
            t,
            lang,
            me,
            id,
            FormValues::new(t, &input, draft),
            Some(t.recipe_title_required.into()),
            images,
            Flash::default(),
            queue,
        );
    }
    let was_draft = match id {
        Some(id) => db::recipes::get(&s.db, id)
            .await?
            .is_some_and(|r| r.is_draft()),
        None => false,
    };
    let id = match id {
        Some(id) => {
            db::recipes::update(&s.db, id, &input).await?;
            if input.status == Some(Status::Published) {
                db::imports::approved(&s.db, id).await?;
            }
            id
        }
        None => db::recipes::create(&s.db, &input, &Origin::default()).await?,
    };
    let (_, rejected) = store_photos(&s, id, f.photos).await?;
    if rejected {
        return Ok(redirect_err(&queue.edit_url(id), t.photo_invalid));
    }
    if queue.is_empty() {
        return Ok(redirect_ok(&format!("/recipes/{id}"), t.recipe_saved));
    }
    let msg = if input.status == Some(Status::Draft) {
        (t.recipe_saved_draft)(&input.title)
    } else if was_draft {
        (t.recipe_published)(&input.title)
    } else {
        (t.recipe_saved_named)(&input.title)
    };
    Ok(queue.advance(&msg, &(t.queue_done)(queue.of)))
}

pub async fn delete(
    State(s): State<AppState>,
    lang: Lang,
    me: Me,
    Path(id): Path<i64>,
    Query(q): Query<QueueQuery>,
) -> AppResult<Response> {
    me.chef()?;
    db::recipes::trash(&s.db, id).await?;
    let t = lang.tr();
    let queue = Queue::from_query(&q);
    Ok(queue.advance(t.recipe_deleted, &(t.queue_done)(queue.of)))
}

// ---------------------------------------------------------------------------
// Several recipes at once

/// `GET /recipes/queue`: work through all drafts, one form after another.
pub async fn queue_drafts(
    State(s): State<AppState>,
    lang: Lang,
    me: Me,
    Query(q): Query<QueueQuery>,
) -> AppResult<Response> {
    me.chef()?;
    let ids = db::recipes::draft_ids(&s.db, MAX_QUEUE as i64).await?;
    let back = Some(safe_back(&q.back))
        .filter(|b| !b.is_empty())
        .unwrap_or_else(|| "/recipes".into());
    Ok(match Queue::start(&ids, &back) {
        Some((first, queue)) => Redirect::to(&queue.edit_url(first)).into_response(),
        None => redirect_ok(&back, lang.tr().review_empty),
    })
}

/// `POST /recipes/bulk`: the selected recipes (`ids`, repeated) are edited
/// one after another (`action=edit`), published or deleted.
pub async fn bulk(
    State(s): State<AppState>,
    lang: Lang,
    me: Me,
    body: axum::body::Bytes,
) -> AppResult<Response> {
    me.chef()?;
    let t = lang.tr();
    let mut ids = Vec::new();
    let mut action = String::new();
    let mut back = String::new();
    for (k, v) in url::form_urlencoded::parse(&body) {
        match k.as_ref() {
            "ids" => {
                if let Ok(id) = v.parse::<i64>()
                    && !ids.contains(&id)
                {
                    ids.push(id);
                }
            }
            "action" => action = v.into_owned(),
            "back" => back = v.into_owned(),
            _ => {}
        }
    }
    let back = match safe_back(&back) {
        b if b.is_empty() => "/recipes".to_string(),
        b => b,
    };
    if ids.is_empty() {
        let sep = if back.contains('?') { '&' } else { '?' };
        return Ok(redirect_err(
            &format!("{back}{sep}select=1"),
            t.nothing_selected,
        ));
    }
    Ok(match action.as_str() {
        "edit" => match Queue::start(&ids, &back) {
            Some((first, queue)) => Redirect::to(&queue.edit_url(first)).into_response(),
            None => redirect_err(&back, t.nothing_selected),
        },
        "publish" => {
            let mut n = 0;
            for id in ids {
                if db::recipes::get(&s.db, id).await?.is_some() {
                    db::imports::approve(&s.db, id).await?;
                    n += 1;
                }
            }
            redirect_ok(&back, &(t.recipes_published)(n))
        }
        "delete" => {
            let mut n = 0;
            for id in ids {
                if db::recipes::trash(&s.db, id).await? {
                    n += 1;
                }
            }
            redirect_ok(&back, &(t.recipes_trashed)(n))
        }
        _ => return Err(AppError::BadRequest("unknown action".into())),
    })
}

// ---------------------------------------------------------------------------
// Trash

struct TrashCard {
    id: i64,
    title: String,
    draft: bool,
    thumb: Option<String>,
    when: String,
}

#[derive(Template)]
#[template(path = "trash.html")]
struct TrashPage {
    t: &'static Tr,
    lang: Lang,
    title: String,
    nav: &'static str,
    me: Option<User>,
    flash: Flash,
    cards: Vec<TrashCard>,
    days: i64,
}

/// `GET /recipes/trash`: deleted recipes, until their time is over.
pub async fn trash(
    State(s): State<AppState>,
    lang: Lang,
    me: Me,
    Query(flash): Query<Flash>,
) -> AppResult<Response> {
    me.chef()?;
    s.purge_trash().await?;
    let t = lang.tr();
    let days = db::settings::household(&s.db).await?.trash_days;
    let cards = db::recipes::trashed(&s.db)
        .await?
        .into_iter()
        .map(|r| TrashCard {
            when: (t.trashed_on)(
                &lang.day(r.deleted_at),
                &lang.day(r.deleted_at + days * 86_400),
            ),
            draft: r.status == "draft",
            id: r.id,
            title: r.title,
            thumb: r.thumb,
        })
        .collect();
    render(&TrashPage {
        t,
        lang,
        title: t.trash_title.into(),
        nav: "recipes",
        me: Some(me.0),
        flash,
        cards,
        days,
    })
}

pub async fn restore(
    State(s): State<AppState>,
    lang: Lang,
    me: Me,
    Path(id): Path<i64>,
) -> AppResult<Response> {
    me.chef()?;
    let title = db::recipes::restore(&s.db, id)
        .await?
        .ok_or(AppError::NotFound)?;
    Ok(redirect_ok(
        "/recipes/trash",
        &(lang.tr().recipe_restored)(&title),
    ))
}

/// Delete one recipe of the trash for good.
pub async fn purge(
    State(s): State<AppState>,
    lang: Lang,
    me: Me,
    Path(id): Path<i64>,
) -> AppResult<Response> {
    me.chef()?;
    let (n, files) = db::recipes::purge(&s.db, Some(id), 0).await?;
    if n == 0 {
        return Err(AppError::NotFound);
    }
    s.images.remove(&files).await;
    Ok(redirect_ok("/recipes/trash", lang.tr().recipe_purged))
}

pub async fn empty_trash(State(s): State<AppState>, lang: Lang, me: Me) -> AppResult<Response> {
    me.chef()?;
    let (n, files) = db::recipes::purge(&s.db, None, i64::MAX).await?;
    s.images.remove(&files).await;
    Ok(redirect_ok("/recipes/trash", &(lang.tr().trash_emptied)(n)))
}

// ---------------------------------------------------------------------------
// Photos

pub async fn add_photos(
    State(s): State<AppState>,
    lang: Lang,
    me: Me,
    Path(id): Path<i64>,
    Query(q): Query<QueueQuery>,
    m: Multipart,
) -> AppResult<Response> {
    me.chef()?;
    db::recipes::get(&s.db, id)
        .await?
        .ok_or(AppError::NotFound)?;
    let f = Fields::read(m).await?;
    let t = lang.tr();
    let back = format!("{}#photos", Queue::from_query(&q).edit_url(id));
    let (saved, rejected) = store_photos(&s, id, f.photos).await?;
    Ok(if rejected {
        redirect_err(&back, t.photo_invalid)
    } else {
        redirect_ok(&back, &(t.photos_saved)(saved))
    })
}

pub async fn delete_photo(
    State(s): State<AppState>,
    lang: Lang,
    me: Me,
    Path((id, image)): Path<(i64, i64)>,
    Query(q): Query<QueueQuery>,
) -> AppResult<Response> {
    me.chef()?;
    if let Some(stored) = db::recipes::remove_image(&s.db, id, image).await? {
        s.images.remove(&[stored]).await;
    }
    Ok(redirect_ok(
        &format!("{}#photos", Queue::from_query(&q).edit_url(id)),
        lang.tr().photo_deleted,
    ))
}

pub async fn cover_photo(
    State(s): State<AppState>,
    me: Me,
    Path((id, image)): Path<(i64, i64)>,
    Query(q): Query<QueueQuery>,
) -> AppResult<Redirect> {
    me.chef()?;
    db::recipes::make_cover(&s.db, id, image).await?;
    Ok(Redirect::to(&format!(
        "{}#photos",
        Queue::from_query(&q).edit_url(id)
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fields(pairs: &[(&str, &str)]) -> Fields {
        Fields {
            text: pairs
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
            photos: vec![],
        }
    }

    #[test]
    fn form_rows_and_pasted_lines() {
        let f = fields(&[
            ("title", "  Pasta al limone "),
            ("servings", "4"),
            ("tags", "#Pasta, Schnell"),
            ("status", "draft"),
            ("ing_qty_0", "250"),
            ("ing_unit_0", "g"),
            ("ing_name_0", "Spaghetti"),
            ("ing_cat_0", "dry_goods"),
            ("ing_qty_1", ""),
            ("ing_unit_1", "none"),
            ("ing_name_1", ""),
            ("ing_qty_2", "1,5"),
            ("ing_unit_2", "tbsp"),
            ("ing_name_2", "Butter"),
            ("ing_cat_2", "dairy"),
            ("ing_staple_2", "1"),
            ("ing_text", "1 Zitrone, Abrieb\n\nSalz"),
            ("steps", "1. Nudeln kochen\n\n2) Sauce rühren\n"),
        ]);
        let r = parse_form(&f, &Household::default());
        assert_eq!(r.title, "Pasta al limone");
        assert_eq!(r.servings, 4);
        assert_eq!(r.tags, vec!["pasta", "schnell"]);
        assert_eq!(r.status, Some(Status::Draft));
        assert_eq!(r.ingredients.len(), 4);
        assert_eq!(r.ingredients[0].quantity, Some(250.0));
        assert!(r.ingredients[1].is_staple);
        assert_eq!(r.ingredients[1].quantity, Some(1.5));
        assert_eq!(r.ingredients[2].name, "Zitrone");
        assert_eq!(r.ingredients[2].note, "Abrieb");
        assert_eq!(r.ingredients[2].category, Category::Produce);
        assert_eq!(r.ingredients[3].name, "Salz");
        assert!(r.ingredients[3].is_staple, "on the default staple list");
        assert_eq!(r.steps, vec!["Nudeln kochen", "Sauce rühren"]);
    }

    #[test]
    fn servings_fall_back_to_household() {
        let r = parse_form(
            &fields(&[("title", "x"), ("servings", "0")]),
            &Household::default(),
        );
        assert_eq!(r.servings, 2);
        assert_eq!(r.status, Some(Status::Published));
    }
}
