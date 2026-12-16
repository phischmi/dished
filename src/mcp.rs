//! MCP server (Streamable HTTP). The assistant reads imported Instagram
//! captions and turns them into recipe drafts; dished stores them for a
//! chef's review.

use std::sync::Arc;

use chrono::TimeZone;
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
    units::{Category, Unit},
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
how many drafts are waiting and give the review_url."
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
