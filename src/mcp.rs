//! MCP server (Streamable HTTP). The assistant reads imported Instagram
//! captions and turns them into recipe drafts, and proposes week plans;
//! dished stores both for a chef's review.

use std::sync::Arc;

use chrono::{Datelike, Duration, NaiveDate, TimeZone};
use rmcp::{
    Json, ServerHandler,
    handler::server::{router::tool::ToolRouter, wrapper::Parameters},
    model::{Implementation, ServerCapabilities, ServerConfig},
    tool, tool_handler, tool_router,
    transport::streamable_http_server::{
        StreamableHttpServerConfig, StreamableHttpService, session::local::LocalSessionManager,
    },
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;

use crate::{
    app::AppState,
    db::{
        self,
        imports::{BatchState, Outcome},
    },
    import::drafts::{self, PostResult},
    planning::{monday, parse_week, recommend, week_days},
    units::{Category, Unit},
    web::views::today,
};

const DEFAULT_BATCH: i64 = 10;
const MAX_BATCH: i64 = 25;

/// Server instructions shown to the assistant when it connects.
pub fn instructions() -> String {
    "\
dished is the household's meal planner. Its recipe library is filled from the cook's Instagram \
posts: dished imported the posts, you read their captions and turn the recipes in them into \
structured drafts, and a chef reviews the drafts in dished.

Import workflow (follow these steps in order):
1. get_import_instructions – the rules for drafts, the allowed units and categories, the \
household's pantry list and the existing tags.
2. get_pending_posts – a batch of imported posts (oldest first) with a batch_id. This call \
changes nothing; calling it again returns the same batch until it is submitted.
3. For every post of the batch decide whether its caption is a recipe and, if so, extract it \
following the rules.
4. submit_recipe_drafts(batch_id, results) – one result per post of the batch. The whole call \
is checked first; if anything is wrong nothing is stored and the error lists every problem: \
fix them and call again. Submitting the same batch again is harmless.
5. If remaining_after_batch > 0, repeat steps 2–4. At the end tell the user in one short line \
how many drafts are waiting and give the review_url.

Planning workflow (dinners, Monday to Sunday):
1. get_planning_context(week) – the week's planned meals and free days, open wishes, ranked \
recommendations with reasons, recent meals and the household's servings.
2. Choose a dinner for each free day the user wants planned: honour wishes, prefer recipes not \
cooked for a long time, vary the dishes across the week, follow what the user asked for.
3. propose_week_plan(week, entries, note) – dished stores the proposal; nothing enters the plan \
until a chef accepts it. Tell the user in one short line and give the review_url."
        .to_string()
}

fn internal(e: anyhow::Error) -> String {
    tracing::error!(error = ?e, "mcp tool failed");
    format!("Internal error in dished: {e}")
}

fn date(ts: Option<i64>) -> Option<String> {
    let tz = crate::web::views::tz();
    ts.and_then(|t| tz.timestamp_opt(t, 0).single())
        .map(|d| d.format("%Y-%m-%d").to_string())
}

#[derive(Clone)]
pub struct DishedMcp {
    state: AppState,
    tool_router: ToolRouter<Self>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct UnitInfo {
    pub code: &'static str,
    /// What it stands for, with common spellings in captions.
    pub meaning: &'static str,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct CategoryInfo {
    pub code: &'static str,
    pub meaning: &'static str,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct InstructionsResponse {
    /// How to turn a caption into a draft. Follow these rules.
    pub rules: Vec<&'static str>,
    /// Allowed unit codes for ingredients.
    pub units: Vec<UnitInfo>,
    /// Allowed shop categories for ingredients.
    pub categories: Vec<CategoryInfo>,
    /// The household's pantry items: mark ingredients like these is_staple=true.
    pub pantry: Vec<String>,
    /// Servings used when a post does not state any.
    pub default_servings: i64,
    /// Tags already in use, most used first. Prefer these.
    pub existing_tags: Vec<String>,
    /// Posts waiting to be read.
    pub pending_posts: i64,
}

fn unit_meaning(u: Unit) -> &'static str {
    match u {
        Unit::G => "gram (g, Gramm)",
        Unit::Kg => "kilogram (kg)",
        Unit::Ml => "millilitre (ml); convert dl and cl to ml (1 dl = 100 ml)",
        Unit::L => "litre (l, Liter)",
        Unit::Tsp => "teaspoon (TL, Teelöffel, tsp)",
        Unit::Tbsp => "tablespoon (EL, Esslöffel, tbsp)",
        Unit::Cup => "cup (Tasse, cup)",
        Unit::Piece => "piece (Stück, Stk.) – only when the caption says so; plain counts use none",
        Unit::Pinch => "pinch (Prise); quantity may be left out",
        Unit::Can => "can (Dose)",
        Unit::Jar => "jar (Glas)",
        Unit::Pack => "pack (Packung, Pck., Päckchen, Beutel)",
        Unit::Bunch => "bunch (Bund)",
        Unit::Clove => "clove (Zehe, e.g. Knoblauchzehe → name Knoblauch, unit clove)",
        Unit::Slice => "slice (Scheibe)",
        Unit::Sprig => "sprig (Zweig)",
        Unit::Handful => "handful (Handvoll); quantity may be left out",
        Unit::None => "no unit: whole things counted (2 Eier → quantity 2, unit none) or no amount",
    }
}

fn category_meaning(c: Category) -> &'static str {
    match c {
        Category::Produce => "fruit, vegetables, fresh herbs",
        Category::Dairy => "milk, cheese, butter, cream, yoghurt, eggs",
        Category::MeatFish => "meat, sausage, fish, seafood",
        Category::DryGoods => {
            "pasta, rice, flour, sugar, oil, vinegar, canned and jarred goods, \
                               stock, nuts, baking supplies"
        }
        Category::Spices => "dried herbs and spices, salt, pepper",
        Category::Frozen => "frozen goods",
        Category::Other => "anything else",
    }
}

const RULES: &[&str] = &[
    "A post is a recipe only if its caption lists ingredients. Food photos, restaurant visits, \
     teasers without ingredients and everything else: is_recipe=false with a short reason.",
    "Keep the language of the post (usually German) for title, ingredients, notes and steps. \
     Do not translate.",
    "title: the dish's name, short, without emojis, hashtags or exclamations \
     (\"Pasta al limone\", not \"🍋 Die BESTE Zitronenpasta!!! #pasta\").",
    "description: one or two plain sentences from the caption about the dish (taste, occasion, \
     time needed). Empty if the caption has nothing beyond ingredients and steps.",
    "servings: only if the caption states it (\"für 4 Personen\", \"2 Portionen\"); otherwise \
     leave it out.",
    "ingredients: one entry per ingredient in the caption's order. quantity as a number \
     (½ → 0.5, a range \"2-3\" → 2 and \"2-3\" in note), unit as one of the codes, name without \
     amount and preparation, note for preparation or remarks (\"gewürfelt\", \"optional\", \
     \"zum Servieren\"). Never invent amounts: \"etwas Salz\" → name Salz without quantity.",
    "Several components (Teig, Füllung, Topping) go into one ingredient list; put the component \
     into note (\"für die Füllung\") when it matters.",
    "category: the shop section (see categories). is_staple: true for pantry items like the \
     household's pantry list; leave both out if unsure – dished guesses them.",
    "steps: the preparation as separate instructions in order, without numbering or emojis. \
     Split long paragraphs at natural steps. Leave out if the caption has no instructions.",
    "tags: 2–5 lower-case tags such as dish type (suppe, pasta, salat, kuchen), main ingredient, \
     cuisine or properties (vegetarisch, vegan, schnell). Reuse existing tags.",
    "If one caption holds several recipes, draft the main one and mention the others in the \
     description.",
];

#[derive(Debug, Deserialize, JsonSchema)]
pub struct PendingParams {
    /// Maximum number of posts in a new batch (default 10, max 25). An open
    /// batch is returned as it is.
    #[serde(default)]
    pub limit: Option<i64>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct PendingPostInfo {
    pub post_id: i64,
    /// Date of the post (YYYY-MM-DD).
    pub posted_on: Option<String>,
    /// The caption, the source of the recipe.
    pub caption: String,
    /// Photos imported with the post (they become the recipe's photos).
    pub photos: i64,
    /// Videos in the post (not imported).
    pub videos: i64,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct PendingResponse {
    /// Pass this to submit_recipe_drafts. Null when nothing is pending.
    pub batch_id: Option<String>,
    pub posts: Vec<PendingPostInfo>,
    /// Pending posts not in this batch.
    pub remaining_after_batch: i64,
    /// What to do next.
    pub next_step: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct SubmitParams {
    /// The batch_id from get_pending_posts.
    pub batch_id: String,
    /// Exactly one result per post of the batch.
    pub results: Vec<PostResult>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct SubmitResponse {
    /// "submitted", or "already_submitted" when this batch was submitted
    /// before (nothing changed now).
    pub status: &'static str,
    pub batch_id: String,
    pub drafts_created: i64,
    pub not_recipes: i64,
    /// Pending posts left for further batches.
    pub remaining_after_batch: i64,
    /// Drafts waiting for review in total.
    pub drafts_waiting_for_review: i64,
    /// Where a chef reviews the drafts.
    pub review_url: String,
    pub next_step: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct WeekParams {
    /// Any day of the week to plan (YYYY-MM-DD). Default: the current week.
    #[serde(default)]
    pub week: Option<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct PlannedMeal {
    pub recipe_id: i64,
    pub title: String,
    pub servings: i64,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct DayInfo {
    /// YYYY-MM-DD
    pub day: String,
    pub weekday: String,
    pub meals: Vec<PlannedMeal>,
    pub in_past: bool,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct WishInfo {
    pub recipe_id: i64,
    pub title: String,
    pub wished_by: Vec<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct RecommendationInfo {
    pub recipe_id: i64,
    pub title: String,
    pub tags: Vec<String>,
    /// YYYY-MM-DD, null if never cooked.
    pub last_cooked: Option<String>,
    /// Why it ranks where it does, best first.
    pub reasons: Vec<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct RecentMeal {
    pub day: String,
    pub title: String,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct OpenProposalInfo {
    pub proposal_id: i64,
    pub meals: usize,
    pub review_url: String,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct PlanningContext {
    pub today: String,
    /// Monday of the week (YYYY-MM-DD). Pass it to propose_week_plan.
    pub week: String,
    pub days: Vec<DayInfo>,
    /// Days of the week from today on with no dinner planned yet.
    pub free_days: Vec<String>,
    /// Servings cooked by default; propose other servings only when asked.
    pub household_servings: i64,
    pub open_wishes: Vec<WishInfo>,
    /// Published recipes ranked for this week (best first, up to 30).
    pub recommendations: Vec<RecommendationInfo>,
    /// Dinners of the last three weeks, newest first.
    pub recent_meals: Vec<RecentMeal>,
    /// A proposal for this week still waiting for a chef. A new proposal
    /// replaces it.
    pub open_proposal: Option<OpenProposalInfo>,
    pub next_step: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProposedMeal {
    /// YYYY-MM-DD, a day of the proposed week.
    pub day: String,
    pub recipe_id: i64,
    /// Only if it should differ from the household's servings (1–50).
    #[serde(default)]
    pub servings: Option<i64>,
    /// One short sentence for the chef: why this dish on this day.
    #[serde(default)]
    pub reason: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ProposeParams {
    /// Monday (or any day) of the week, YYYY-MM-DD.
    pub week: String,
    /// One or more dinners, at most one per day.
    pub entries: Vec<ProposedMeal>,
    /// Optional short note to the chef about the whole week.
    #[serde(default)]
    pub note: String,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct ProposeResponse {
    pub proposal_id: i64,
    pub week: String,
    pub meals: usize,
    /// Proposed days that already have a dinner; they are skipped when the
    /// chef accepts.
    pub days_already_planned: Vec<String>,
    /// Where a chef accepts or rejects the proposal.
    pub review_url: String,
    pub next_step: String,
}

const MAX_REASON: usize = 300;
const MAX_NOTE: usize = 1000;

#[tool_router(router = tool_router)]
impl DishedMcp {
    pub fn new(state: AppState) -> Self {
        Self {
            state,
            tool_router: Self::tool_router(),
        }
    }

    #[tool(
        name = "get_import_instructions",
        description = "Step 1 of an import run. Returns the rules for turning an Instagram \
        caption into a recipe draft, the allowed unit and category codes, the household's \
        pantry list, the default servings, the existing tags and the number of pending posts. \
        Read-only."
    )]
    pub async fn get_import_instructions(&self) -> Result<Json<InstructionsResponse>, String> {
        let db = &self.state.db;
        let household = db::settings::household(db).await.map_err(internal)?;
        let tags = db::recipes::tag_counts(db).await.map_err(internal)?;
        let pending = db::imports::counts(db).await.map_err(internal)?.pending;
        Ok(Json(InstructionsResponse {
            rules: RULES.to_vec(),
            units: Unit::ALL
                .iter()
                .map(|u| UnitInfo {
                    code: u.code(),
                    meaning: unit_meaning(*u),
                })
                .collect(),
            categories: Category::ALL
                .iter()
                .map(|c| CategoryInfo {
                    code: c.code(),
                    meaning: category_meaning(*c),
                })
                .collect(),
            pantry: household.staples,
            default_servings: household.default_servings,
            existing_tags: tags.into_iter().map(|(t, _)| t).collect(),
            pending_posts: pending,
        }))
    }

    #[tool(
        name = "get_pending_posts",
        description = "Step 2 of an import run. Returns a batch of imported Instagram posts \
        (oldest first) with their captions and a batch_id. Changes nothing: while the batch is \
        not submitted, every call returns the same batch_id and posts. Afterwards call \
        submit_recipe_drafts with this batch_id and one result per post. If batch_id is null, \
        nothing is pending."
    )]
    pub async fn get_pending_posts(
        &self,
        Parameters(p): Parameters<PendingParams>,
    ) -> Result<Json<PendingResponse>, String> {
        let db = &self.state.db;
        let limit = p.limit.unwrap_or(DEFAULT_BATCH).clamp(1, MAX_BATCH);
        let batch = db::imports::open_batch(db, limit).await.map_err(internal)?;
        let remaining = db::imports::remaining_after(db, batch.as_ref().map(|b| b.id.as_str()))
            .await
            .map_err(internal)?;
        Ok(Json(match batch {
            None => PendingResponse {
                batch_id: None,
                posts: Vec::new(),
                remaining_after_batch: 0,
                next_step: "Nothing pending. If the user expected posts, they import their \
                            Instagram export in dished under Import first."
                    .into(),
            },
            Some(b) => PendingResponse {
                next_step: format!(
                    "Read each caption, then call submit_recipe_drafts(batch_id=\"{}\", \
                     results=[...]) with one result per post ({} posts).",
                    b.id,
                    b.posts.len()
                ),
                batch_id: Some(b.id),
                posts: b
                    .posts
                    .into_iter()
                    .map(|p| PendingPostInfo {
                        post_id: p.id,
                        posted_on: date(p.posted_at),
                        caption: p.caption,
                        photos: p.images,
                        videos: p.videos,
                    })
                    .collect(),
                remaining_after_batch: remaining,
            },
        }))
    }

    #[tool(
        name = "submit_recipe_drafts",
        description = "Step 4 of an import run. Stores the results for a batch from \
        get_pending_posts: for each post either {post_id, is_recipe: true, recipe: {...}} or \
        {post_id, is_recipe: false, reason}. The call is validated as a whole – unknown or \
        missing post_ids, duplicates, unknown units or categories, empty titles or ingredient \
        names, impossible quantities – and rejected without storing anything; the error lists \
        every problem. On success the recipes become drafts with the post's photos, waiting \
        for a chef's review in dished. Idempotent: submitting a batch again returns status \
        \"already_submitted\" and changes nothing."
    )]
    pub async fn submit_recipe_drafts(
        &self,
        Parameters(p): Parameters<SubmitParams>,
    ) -> Result<Json<SubmitResponse>, String> {
        let db = &self.state.db;
        let posts = match db::imports::batch_state(db, &p.batch_id)
            .await
            .map_err(internal)?
        {
            BatchState::Unknown => {
                return Err(format!(
                    "Unknown batch_id \"{}\". Call get_pending_posts for the current batch.",
                    p.batch_id
                ));
            }
            BatchState::Submitted(outcome) => {
                return self
                    .response("already_submitted", p.batch_id, outcome)
                    .await;
            }
            BatchState::Open(posts) => posts,
        };
        let household = db::settings::household(db).await.map_err(internal)?;
        let checked = drafts::check(&posts, &p.results, &household).map_err(|errors| {
            format!(
                "Rejected, nothing was stored. Fix these problems and submit the whole batch \
                 again:\n- {}",
                errors.join("\n- ")
            )
        })?;
        match db::imports::submit(db, &p.batch_id, &checked)
            .await
            .map_err(internal)?
        {
            Some((outcome, remove)) => {
                self.state.images.remove(&remove).await;
                tracing::info!(
                    batch = %p.batch_id, drafts = outcome.drafts_created,
                    not_recipes = outcome.not_recipes, "import batch submitted"
                );
                self.response("submitted", p.batch_id, outcome).await
            }
            // Submitted by a parallel call meanwhile.
            None => match db::imports::batch_state(db, &p.batch_id)
                .await
                .map_err(internal)?
            {
                BatchState::Submitted(outcome) => {
                    self.response("already_submitted", p.batch_id, outcome)
                        .await
                }
                _ => Err(internal(anyhow::anyhow!("batch vanished"))),
            },
        }
    }

    #[tool(
        name = "get_planning_context",
        description = "Step 1 of planning a week of dinners. Returns the week's days with \
        planned meals and the free days, open wishes, published recipes ranked for the week \
        with reasons (wishes, days since last cooked, variety), the dinners of the last three \
        weeks, the household's servings and any open proposal. Read-only."
    )]
    pub async fn get_planning_context(
        &self,
        Parameters(p): Parameters<WeekParams>,
    ) -> Result<Json<PlanningContext>, String> {
        let db = &self.state.db;
        let today = today();
        let mon = match p.week.as_deref() {
            Some(w) => {
                parse_week(w).ok_or_else(|| format!("week \"{w}\" is not a date (YYYY-MM-DD)"))?
            }
            None => monday(today),
        };
        let days = week_days(mon);
        let household = db::settings::household(db).await.map_err(internal)?;
        let entries = db::plan::entries(db, days[0], days[6])
            .await
            .map_err(internal)?;
        let ymd = |d: NaiveDate| d.format("%Y-%m-%d").to_string();
        let day_infos: Vec<DayInfo> = days
            .iter()
            .map(|d| DayInfo {
                day: ymd(*d),
                weekday: d.weekday().to_string(),
                in_past: *d < today,
                meals: entries
                    .iter()
                    .filter(|e| e.day == ymd(*d))
                    .map(|e| PlannedMeal {
                        recipe_id: e.recipe_id,
                        title: e.title.clone(),
                        servings: e.servings.unwrap_or(household.default_servings),
                    })
                    .collect(),
            })
            .collect();
        let free_days = day_infos
            .iter()
            .filter(|d| d.meals.is_empty() && !d.in_past)
            .map(|d| d.day.clone())
            .collect();
        let week_ids: Vec<i64> = entries.iter().map(|e| e.recipe_id).collect();
        let week_tags = db::plan::tags_between(db, days[0], days[6])
            .await
            .map_err(internal)?;
        let candidates = db::plan::candidates(db, today).await.map_err(internal)?;
        let recommendations = recommend(&candidates, today, &week_ids, &week_tags)
            .into_iter()
            .take(30)
            .map(|r| {
                let c = candidates.iter().find(|c| c.recipe_id == r.recipe_id);
                RecommendationInfo {
                    recipe_id: r.recipe_id,
                    title: r.title,
                    tags: c.map(|c| c.tags.clone()).unwrap_or_default(),
                    last_cooked: c.and_then(|c| c.last_cooked).map(ymd),
                    reasons: r.reasons.iter().map(|x| x.text()).collect(),
                }
            })
            .collect();
        let mut recent: Vec<RecentMeal> =
            db::plan::entries(db, today - Duration::days(21), today - Duration::days(1))
                .await
                .map_err(internal)?
                .into_iter()
                .map(|e| RecentMeal {
                    day: e.day,
                    title: e.title,
                })
                .collect();
        recent.reverse();
        let open_wishes = db::plan::open_wishes(db)
            .await
            .map_err(internal)?
            .into_iter()
            .map(|w| WishInfo {
                wished_by: w.names(),
                recipe_id: w.recipe_id,
                title: w.title,
            })
            .collect();
        let open_proposal = db::plan::open_proposal(db, mon)
            .await
            .map_err(internal)?
            .map(|p| OpenProposalInfo {
                review_url: self.proposal_url(p.id),
                proposal_id: p.id,
                meals: p.entries.len(),
            });
        Ok(Json(PlanningContext {
            today: ymd(today),
            week: ymd(mon),
            days: day_infos,
            free_days,
            household_servings: household.default_servings,
            open_wishes,
            recommendations,
            recent_meals: recent,
            open_proposal,
            next_step: "Pick dinners for the free days the user wants planned, then call \
                        propose_week_plan(week, entries, note)."
                .into(),
        }))
    }

    #[tool(
        name = "propose_week_plan",
        description = "Step 3 of planning a week. Stores a proposal of dinners for the week: \
        entries [{day, recipe_id, servings?, reason}] with at most one dinner per day, days \
        within the week, published recipe ids from get_planning_context. Validated as a whole \
        and rejected without storing anything if something is wrong; the error lists every \
        problem. Nothing enters the plan until a chef accepts the proposal in dished; a new \
        proposal for the same week replaces an open one."
    )]
    pub async fn propose_week_plan(
        &self,
        Parameters(p): Parameters<ProposeParams>,
    ) -> Result<Json<ProposeResponse>, String> {
        let db = &self.state.db;
        let mon = parse_week(&p.week)
            .ok_or_else(|| format!("week \"{}\" is not a date (YYYY-MM-DD)", p.week))?;
        let days = week_days(mon);
        let mut errors = Vec::new();
        let mut out = Vec::new();
        if p.entries.is_empty() {
            errors.push("entries is empty: propose at least one dinner".to_string());
        }
        if p.note.chars().count() > MAX_NOTE {
            errors.push(format!("note is longer than {MAX_NOTE} characters"));
        }
        let mut seen = std::collections::HashSet::new();
        for (i, e) in p.entries.iter().enumerate() {
            let at = format!("entries[{i}]");
            let day = NaiveDate::parse_from_str(e.day.trim(), "%Y-%m-%d").ok();
            match day {
                None => errors.push(format!("{at}.day \"{}\" is not a date (YYYY-MM-DD)", e.day)),
                Some(d) if !days.contains(&d) => errors.push(format!(
                    "{at}.day {} is not in the week {} – {}",
                    e.day,
                    days[0].format("%Y-%m-%d"),
                    days[6].format("%Y-%m-%d")
                )),
                Some(d) if !seen.insert(d) => {
                    errors.push(format!("{at}.day {}: only one dinner per day", e.day))
                }
                _ => {}
            }
            match db::recipes::get(db, e.recipe_id).await.map_err(internal)? {
                None => errors.push(format!("{at}.recipe_id {} does not exist", e.recipe_id)),
                Some(r) if r.is_draft() => errors.push(format!(
                    "{at}.recipe_id {} is a draft; only published recipes can be planned",
                    e.recipe_id
                )),
                _ => {}
            }
            if let Some(s) = e.servings
                && !(1..=50).contains(&s)
            {
                errors.push(format!("{at}.servings {s} is not between 1 and 50"));
            }
            if e.reason.chars().count() > MAX_REASON {
                errors.push(format!(
                    "{at}.reason is longer than {MAX_REASON} characters"
                ));
            }
            if let Some(d) = day {
                out.push(db::plan::ProposedEntry {
                    day: d,
                    recipe_id: e.recipe_id,
                    servings: e.servings,
                    reason: e.reason.trim().to_string(),
                });
            }
        }
        if !errors.is_empty() {
            return Err(format!(
                "Rejected, nothing was stored. Fix these problems and propose the whole week \
                 again:\n- {}",
                errors.join("\n- ")
            ));
        }
        out.sort_by_key(|e| e.day);
        let id = db::plan::propose(db, mon, &out, p.note.trim())
            .await
            .map_err(internal)?;
        let existing = db::plan::entries(db, days[0], days[6])
            .await
            .map_err(internal)?;
        let days_already_planned = out
            .iter()
            .map(|e| e.day.format("%Y-%m-%d").to_string())
            .filter(|d| existing.iter().any(|x| &x.day == d))
            .collect();
        tracing::info!(proposal = id, meals = out.len(), "week plan proposed");
        Ok(Json(ProposeResponse {
            proposal_id: id,
            week: mon.format("%Y-%m-%d").to_string(),
            meals: out.len(),
            days_already_planned,
            review_url: self.proposal_url(id),
            next_step: "Tell the user in one short line that the proposal waits for a chef \
                        and give the review_url."
                .into(),
        }))
    }

    fn proposal_url(&self, id: i64) -> String {
        format!("{}/plan/proposals/{id}", self.state.cfg.base())
    }

    async fn response(
        &self,
        status: &'static str,
        batch_id: String,
        outcome: Outcome,
    ) -> Result<Json<SubmitResponse>, String> {
        let db = &self.state.db;
        let remaining = db::imports::remaining_after(db, None)
            .await
            .map_err(internal)?;
        let waiting = db::imports::review_count(db).await.map_err(internal)?;
        Ok(Json(SubmitResponse {
            status,
            batch_id,
            drafts_created: outcome.drafts_created,
            not_recipes: outcome.not_recipes,
            remaining_after_batch: remaining,
            drafts_waiting_for_review: waiting,
            review_url: format!("{}/import/review", self.state.cfg.base()),
            next_step: if remaining > 0 {
                "Call get_pending_posts for the next batch.".into()
            } else {
                "All posts are read. Tell the user in one short line how many drafts wait for \
                 review and give the review_url."
                    .into()
            },
        }))
    }
}

#[tool_handler(router = self.tool_router)]
impl ServerHandler for DishedMcp {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(
                Implementation::new("dished", env!("CARGO_PKG_VERSION"))
                    .with_title("dished meal planner"),
            )
            .with_instructions(instructions())
    }
}

/// Build the Streamable HTTP tower service for `/mcp`.
pub fn service(
    state: AppState,
    shutdown: CancellationToken,
) -> StreamableHttpService<DishedMcp, LocalSessionManager> {
    let config = StreamableHttpServerConfig::default()
        // Stateless: no server-side sessions, survives container restarts.
        .with_legacy_session_mode(false)
        .with_json_response(true)
        .with_allowed_hosts(state.cfg.mcp_allowed_hosts())
        .with_cancellation_token(shutdown);
    StreamableHttpService::new(
        move || Ok(DishedMcp::new(state.clone())),
        Arc::new(LocalSessionManager::default()),
        config,
    )
}
