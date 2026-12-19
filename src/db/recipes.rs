//! Recipes with tags, photos, ingredients and steps.

use anyhow::Result;
use serde::Serialize;

use super::{Db, begin_write, now};
use crate::{
    images::Stored,
    units::{Category, Unit},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Draft,
    Published,
}

impl Status {
    pub fn code(self) -> &'static str {
        match self {
            Status::Draft => "draft",
            Status::Published => "published",
        }
    }

    pub fn from_code(s: &str) -> Option<Status> {
        match s {
            "draft" => Some(Status::Draft),
            "published" => Some(Status::Published),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Recipe {
    pub id: i64,
    pub title: String,
    pub description: String,
    pub servings: i64,
    pub status: String,
    pub source: String,
    pub source_post_id: Option<String>,
    pub source_url: Option<String>,
    pub posted_at: Option<i64>,
    pub created_at: i64,
    pub updated_at: i64,
}

impl Recipe {
    pub fn is_draft(&self) -> bool {
        self.status == "draft"
    }
}

const COLS: &str = "id, title, description, servings, status, source, source_post_id, \
                    source_url, posted_at, created_at, updated_at";

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Ingredient {
    pub quantity: Option<f64>,
    pub unit: Unit,
    pub name: String,
    pub note: String,
    pub category: Category,
    pub is_staple: bool,
}

#[derive(sqlx::FromRow)]
struct IngredientRow {
    quantity: Option<f64>,
    unit: String,
    name: String,
    note: String,
    category: String,
    is_staple: bool,
}

impl From<IngredientRow> for Ingredient {
    fn from(r: IngredientRow) -> Self {
        Ingredient {
            quantity: r.quantity,
            unit: Unit::from_code(&r.unit).unwrap_or(Unit::None),
            name: r.name,
            note: r.note,
            category: Category::from_code(&r.category).unwrap_or(Category::Other),
            is_staple: r.is_staple,
        }
    }
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Image {
    pub id: i64,
    pub position: i64,
    pub file: String,
    pub thumb: String,
}

/// What a form (or an import draft) gives for a recipe.
#[derive(Debug, Clone, Default)]
pub struct RecipeInput {
    pub title: String,
    pub description: String,
    pub servings: i64,
    pub tags: Vec<String>,
    pub status: Option<Status>,
    pub ingredients: Vec<Ingredient>,
    pub steps: Vec<String>,
}

/// Where a recipe came from (for new recipes).
#[derive(Debug, Clone, Default)]
pub struct Origin {
    pub instagram: bool,
    pub post_id: Option<String>,
    pub url: Option<String>,
    pub posted_at: Option<i64>,
}

/// A recipe with everything that belongs to it.
#[derive(Debug, Clone)]
pub struct Full {
    pub recipe: Recipe,
    pub tags: Vec<String>,
    pub images: Vec<Image>,
    pub ingredients: Vec<Ingredient>,
    pub steps: Vec<String>,
}

/// A row of the recipe list.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Card {
    pub id: i64,
    pub title: String,
    pub status: String,
    pub servings: i64,
    pub thumb: Option<String>,
    /// Comma-separated.
    pub tags: Option<String>,
}

impl Card {
    pub fn tag_list(&self) -> Vec<&str> {
        self.tags
            .as_deref()
            .unwrap_or("")
            .split(',')
            .filter(|t| !t.is_empty())
            .collect()
    }
}

/// Normalise tags: lower case, no leading '#', single spaces, unique, sorted.
pub fn clean_tags<I: IntoIterator<Item = S>, S: AsRef<str>>(tags: I) -> Vec<String> {
    let mut out: Vec<String> = tags
        .into_iter()
        .flat_map(|t| {
            t.as_ref()
                .split([',', '#'])
                .map(|p| {
                    p.split_whitespace()
                        .collect::<Vec<_>>()
                        .join(" ")
                        .to_lowercase()
                })
                .collect::<Vec<_>>()
        })
        .filter(|t| !t.is_empty() && t.chars().count() <= 40)
        .collect();
    out.sort();
    out.dedup();
    out
}

fn search_text(title: &str, tags: &[String]) -> String {
    let mut s = title.to_lowercase();
    for t in tags {
        s.push(' ');
        s.push_str(t);
    }
    s
}

async fn write_parts(
    tx: &mut sqlx::Transaction<'static, sqlx::Sqlite>,
    id: i64,
    input: &RecipeInput,
) -> Result<()> {
    for table in ["recipe_tags", "ingredients", "steps"] {
        sqlx::query(sql!("DELETE FROM {table} WHERE recipe_id = ?"))
            .bind(id)
            .execute(&mut **tx)
            .await?;
    }
    for tag in &input.tags {
        sqlx::query("INSERT OR IGNORE INTO recipe_tags (recipe_id, tag) VALUES (?, ?)")
            .bind(id)
            .bind(tag)
            .execute(&mut **tx)
            .await?;
    }
    for (i, ing) in input.ingredients.iter().enumerate() {
        sqlx::query(
            "INSERT INTO ingredients (recipe_id, position, quantity, unit, name, note, category, is_staple) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(id)
        .bind(i as i64)
        .bind(ing.quantity)
        .bind(ing.unit.code())
        .bind(&ing.name)
        .bind(&ing.note)
        .bind(ing.category.code())
        .bind(ing.is_staple)
        .execute(&mut **tx)
        .await?;
    }
    for (i, text) in input.steps.iter().enumerate() {
        sqlx::query("INSERT INTO steps (recipe_id, position, text) VALUES (?, ?, ?)")
            .bind(id)
            .bind(i as i64)
            .bind(text)
            .execute(&mut **tx)
            .await?;
    }
    Ok(())
}

pub async fn create(db: &Db, input: &RecipeInput, origin: &Origin) -> Result<i64> {
    let mut tx = begin_write(db).await?;
    let id = create_in(&mut tx, input, origin).await?;
    tx.commit().await?;
    Ok(id)
}

/// [`create`] inside a running transaction.
pub async fn create_in(
    tx: &mut sqlx::Transaction<'static, sqlx::Sqlite>,
    input: &RecipeInput,
    origin: &Origin,
) -> Result<i64> {
    let t = now();
    let id = sqlx::query(
        "INSERT INTO recipes (title, description, servings, status, source, source_post_id, \
         source_url, posted_at, search, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&input.title)
    .bind(&input.description)
    .bind(input.servings)
    .bind(input.status.unwrap_or(Status::Published).code())
    .bind(if origin.instagram { "instagram" } else { "manual" })
    .bind(&origin.post_id)
    .bind(&origin.url)
    .bind(origin.posted_at)
    .bind(search_text(&input.title, &input.tags))
    .bind(t)
    .bind(t)
    .execute(&mut **tx)
    .await?
    .last_insert_rowid();
    write_parts(tx, id, input).await?;
    Ok(id)
}

/// Replace a recipe's content. The status only changes if `input.status` is set.
pub async fn update(db: &Db, id: i64, input: &RecipeInput) -> Result<bool> {
    let mut tx = begin_write(db).await?;
    let n = sqlx::query(
        "UPDATE recipes SET title = ?, description = ?, servings = ?, \
         status = coalesce(?, status), search = ?, updated_at = ? \
         WHERE id = ? AND deleted_at IS NULL",
    )
    .bind(&input.title)
    .bind(&input.description)
    .bind(input.servings)
    .bind(input.status.map(Status::code))
    .bind(search_text(&input.title, &input.tags))
    .bind(now())
    .bind(id)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if n == 0 {
        return Ok(false);
    }
    write_parts(&mut tx, id, input).await?;
    tx.commit().await?;
    Ok(true)
}

pub async fn set_status(db: &Db, id: i64, status: Status) -> Result<()> {
    sqlx::query(
        "UPDATE recipes SET status = ?, updated_at = ? WHERE id = ? AND deleted_at IS NULL",
    )
    .bind(status.code())
    .bind(now())
    .bind(id)
    .execute(db)
    .await?;
    Ok(())
}

pub async fn get(db: &Db, id: i64) -> Result<Option<Recipe>> {
    Ok(sqlx::query_as(sql!(
        "SELECT {COLS} FROM recipes WHERE id = ? AND deleted_at IS NULL"
    ))
    .bind(id)
    .fetch_optional(db)
    .await?)
}

pub async fn full(db: &Db, id: i64) -> Result<Option<Full>> {
    let Some(recipe) = get(db, id).await? else {
        return Ok(None);
    };
    let tags = sqlx::query_scalar("SELECT tag FROM recipe_tags WHERE recipe_id = ? ORDER BY tag")
        .bind(id)
        .fetch_all(db)
        .await?;
    let images = images(db, id).await?;
    let ingredients: Vec<IngredientRow> = sqlx::query_as(
        "SELECT quantity, unit, name, note, category, is_staple FROM ingredients \
         WHERE recipe_id = ? ORDER BY position",
    )
    .bind(id)
    .fetch_all(db)
    .await?;
    let steps = sqlx::query_scalar("SELECT text FROM steps WHERE recipe_id = ? ORDER BY position")
        .bind(id)
        .fetch_all(db)
        .await?;
    Ok(Some(Full {
        recipe,
        tags,
        images,
        ingredients: ingredients.into_iter().map(Ingredient::from).collect(),
        steps,
    }))
}

/// Filter for the recipe list.
#[derive(Debug, Clone, Default)]
pub struct Filter {
    /// Words that must all occur in title or tags.
    pub query: String,
    pub tag: Option<String>,
    /// Include drafts (chefs only).
    pub drafts: bool,
    pub limit: i64,
}

pub async fn list(db: &Db, f: &Filter) -> Result<Vec<Card>> {
    let words: Vec<String> = f
        .query
        .to_lowercase()
        .split_whitespace()
        .map(|w| format!("%{}%", w.replace(['%', '_'], "")))
        .collect();
    let mut sql = String::from(
        "SELECT r.id, r.title, r.status, r.servings, \
           (SELECT thumb FROM recipe_images i WHERE i.recipe_id = r.id ORDER BY position LIMIT 1) AS thumb, \
           (SELECT group_concat(tag, ',') FROM recipe_tags t WHERE t.recipe_id = r.id) AS tags \
         FROM recipes r WHERE r.deleted_at IS NULL",
    );
    if !f.drafts {
        sql.push_str(" AND r.status = 'published'");
    }
    for _ in &words {
        sql.push_str(" AND r.search LIKE ?");
    }
    if f.tag.is_some() {
        sql.push_str(
            " AND EXISTS (SELECT 1 FROM recipe_tags t WHERE t.recipe_id = r.id AND t.tag = ?)",
        );
    }
    sql.push_str(" ORDER BY r.status = 'published', r.title COLLATE NOCASE LIMIT ?");
    let mut q = sqlx::query_as::<_, Card>(sqlx::AssertSqlSafe(sql));
    for w in &words {
        q = q.bind(w);
    }
    if let Some(t) = &f.tag {
        q = q.bind(t);
    }
    Ok(q.bind(if f.limit > 0 { f.limit } else { 500 })
        .fetch_all(db)
        .await?)
}

/// All tags of published recipes with their count, most used first.
pub async fn tag_counts(db: &Db) -> Result<Vec<(String, i64)>> {
    Ok(sqlx::query_as(
        "SELECT t.tag, count(*) AS n FROM recipe_tags t JOIN recipes r ON r.id = t.recipe_id \
         WHERE r.status = 'published' AND r.deleted_at IS NULL GROUP BY t.tag ORDER BY n DESC, t.tag LIMIT 40",
    )
    .fetch_all(db)
    .await?)
}

pub async fn count(db: &Db, drafts: bool) -> Result<i64> {
    Ok(sqlx::query_scalar(if drafts {
        "SELECT count(*) FROM recipes WHERE deleted_at IS NULL"
    } else {
        "SELECT count(*) FROM recipes WHERE status = 'published' AND deleted_at IS NULL"
    })
    .fetch_one(db)
    .await?)
}

/// Drafts in the order of the recipe list, for working through them.
pub async fn draft_ids(db: &Db, limit: i64) -> Result<Vec<i64>> {
    Ok(sqlx::query_scalar(
        "SELECT id FROM recipes WHERE status = 'draft' AND deleted_at IS NULL ORDER BY title COLLATE NOCASE LIMIT ?",
    )
    .bind(limit)
    .fetch_all(db)
    .await?)
}

pub async fn draft_count(db: &Db) -> Result<i64> {
    Ok(sqlx::query_scalar(
        "SELECT count(*) FROM recipes WHERE status = 'draft' AND deleted_at IS NULL",
    )
    .fetch_one(db)
    .await?)
}

/// Move a recipe to the trash. Its Instagram posts are marked deleted
/// with the same time, so restoring it can bring them back.
pub async fn trash(db: &Db, id: i64) -> Result<bool> {
    let mut tx = begin_write(db).await?;
    let at = now();
    let n = sqlx::query("UPDATE recipes SET deleted_at = ? WHERE id = ? AND deleted_at IS NULL")
        .bind(at)
        .bind(id)
        .execute(&mut *tx)
        .await?
        .rows_affected();
    if n == 0 {
        return Ok(false);
    }
    sqlx::query(
        "UPDATE import_posts SET deleted_at = ?, updated_at = ? \
         WHERE recipe_id = ? AND deleted_at IS NULL",
    )
    .bind(at)
    .bind(at)
    .bind(id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(true)
}

/// Take a recipe out of the trash; returns its title.
pub async fn restore(db: &Db, id: i64) -> Result<Option<String>> {
    let mut tx = begin_write(db).await?;
    let row: Option<(i64, String)> = sqlx::query_as(
        "SELECT deleted_at, title FROM recipes WHERE id = ? AND deleted_at IS NOT NULL",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((at, title)) = row else {
        return Ok(None);
    };
    sqlx::query("UPDATE import_posts SET deleted_at = NULL WHERE recipe_id = ? AND deleted_at = ?")
        .bind(id)
        .bind(at)
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE recipes SET deleted_at = NULL, updated_at = ? WHERE id = ?")
        .bind(now())
        .bind(id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(Some(title))
}

/// A recipe in the trash.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Trashed {
    pub id: i64,
    pub title: String,
    pub status: String,
    pub thumb: Option<String>,
    pub deleted_at: i64,
}

/// The trash, most recently deleted first.
pub async fn trashed(db: &Db) -> Result<Vec<Trashed>> {
    Ok(sqlx::query_as(
        "SELECT r.id, r.title, r.status, r.deleted_at, \
           (SELECT thumb FROM recipe_images i WHERE i.recipe_id = r.id ORDER BY position, id LIMIT 1) AS thumb \
         FROM recipes r WHERE r.deleted_at IS NOT NULL ORDER BY r.deleted_at DESC, r.id DESC",
    )
    .fetch_all(db)
    .await?)
}

pub async fn trash_count(db: &Db) -> Result<i64> {
    Ok(
        sqlx::query_scalar("SELECT count(*) FROM recipes WHERE deleted_at IS NOT NULL")
            .fetch_one(db)
            .await?,
    )
}

/// Delete recipes from the trash for good: `id`, or all deleted before
/// `before`. Returns how many, and the photos to remove.
pub async fn purge(db: &Db, id: Option<i64>, before: i64) -> Result<(i64, Vec<Stored>)> {
    let ids: Vec<i64> = sqlx::query_scalar(
        "SELECT id FROM recipes WHERE deleted_at IS NOT NULL AND (id = ? OR deleted_at < ?)",
    )
    .bind(id.unwrap_or(0))
    .bind(if id.is_some() { i64::MIN } else { before })
    .fetch_all(db)
    .await?;
    let mut files = Vec::new();
    for id in &ids {
        files.extend(delete(db, *id).await?);
    }
    Ok((ids.len() as i64, files))
}

/// Delete a recipe; returns its photos so the caller can remove the files.
/// Instagram posts it came from are marked deleted, so a new import of the
/// same export does not bring them back.
pub async fn delete(db: &Db, id: i64) -> Result<Vec<Stored>> {
    let imgs = images(db, id).await?;
    let mut tx = begin_write(db).await?;
    sqlx::query(
        "UPDATE import_posts SET deleted_at = ?, updated_at = ? \
         WHERE recipe_id = ? AND deleted_at IS NULL",
    )
    .bind(now())
    .bind(now())
    .bind(id)
    .execute(&mut *tx)
    .await?;
    sqlx::query("DELETE FROM recipes WHERE id = ?")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(imgs
        .into_iter()
        .map(|i| Stored {
            file: i.file,
            thumb: i.thumb,
        })
        .collect())
}

// ---------------------------------------------------------------------------
// Photos

pub async fn images(db: &Db, recipe_id: i64) -> Result<Vec<Image>> {
    Ok(sqlx::query_as(
        "SELECT id, position, file, thumb FROM recipe_images WHERE recipe_id = ? ORDER BY position, id",
    )
    .bind(recipe_id)
    .fetch_all(db)
    .await?)
}

pub async fn add_image(db: &Db, recipe_id: i64, s: &Stored) -> Result<i64> {
    let pos: i64 = sqlx::query_scalar(
        "SELECT coalesce(max(position) + 1, 0) FROM recipe_images WHERE recipe_id = ?",
    )
    .bind(recipe_id)
    .fetch_one(db)
    .await?;
    Ok(sqlx::query(
        "INSERT INTO recipe_images (recipe_id, position, file, thumb) VALUES (?, ?, ?, ?)",
    )
    .bind(recipe_id)
    .bind(pos)
    .bind(&s.file)
    .bind(&s.thumb)
    .execute(db)
    .await?
    .last_insert_rowid())
}

/// Remove one photo of a recipe; returns its files.
pub async fn remove_image(db: &Db, recipe_id: i64, image_id: i64) -> Result<Option<Stored>> {
    let row: Option<(String, String)> = sqlx::query_as(
        "DELETE FROM recipe_images WHERE id = ? AND recipe_id = ? RETURNING file, thumb",
    )
    .bind(image_id)
    .bind(recipe_id)
    .fetch_optional(db)
    .await?;
    Ok(row.map(|(file, thumb)| Stored { file, thumb }))
}

/// Make a photo the first one (the cover).
pub async fn make_cover(db: &Db, recipe_id: i64, image_id: i64) -> Result<()> {
    let mut tx = begin_write(db).await?;
    let ids: Vec<i64> = sqlx::query_scalar(
        "SELECT id FROM recipe_images WHERE recipe_id = ? ORDER BY position, id",
    )
    .bind(recipe_id)
    .fetch_all(&mut *tx)
    .await?;
    if !ids.contains(&image_id) {
        return Ok(());
    }
    let order = std::iter::once(image_id).chain(ids.into_iter().filter(|i| *i != image_id));
    for (pos, id) in order.enumerate() {
        sqlx::query("UPDATE recipe_images SET position = ? WHERE id = ?")
            .bind(pos as i64)
            .bind(id)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags_are_cleaned() {
        assert_eq!(
            clean_tags(["#Pasta, vegetarisch", "  Schnell  Gemacht ", "pasta", ""]),
            vec!["pasta", "schnell gemacht", "vegetarisch"]
        );
    }
}
