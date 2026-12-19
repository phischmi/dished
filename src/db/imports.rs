//! Imported Instagram posts, the batches handed to the assistant, and the
//! review of the drafts it made.

use anyhow::Result;
use serde::{Deserialize, Serialize};

use super::{Db, begin_write, now, recipes};
use crate::{
    images::Stored,
    import::{drafts::Checked, instagram::Post},
    util::random_token,
};

// ---------------------------------------------------------------------------
// Posts

pub async fn exists(db: &Db, key: &str) -> Result<bool> {
    Ok(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM import_posts WHERE source_key = ?")
            .bind(key)
            .fetch_one(db)
            .await?
            > 0,
    )
}

/// Store a new post with its photos. Returns `false` if a post with the same
/// key exists already (the caller then removes the photo files).
pub async fn insert_post(db: &Db, post: &Post, images: &[Stored]) -> Result<bool> {
    let t = now();
    let mut tx = begin_write(db).await?;
    let id: Option<i64> = sqlx::query_scalar(
        "INSERT INTO import_posts (source_key, caption, posted_at, videos, imported_at, updated_at) \
         VALUES (?, ?, ?, ?, ?, ?) ON CONFLICT (source_key) DO NOTHING RETURNING id",
    )
    .bind(&post.key)
    .bind(&post.caption)
    .bind(post.posted_at)
    .bind(post.videos as i64)
    .bind(t)
    .bind(t)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(id) = id else {
        return Ok(false);
    };
    for (pos, s) in images.iter().enumerate() {
        sqlx::query(
            "INSERT INTO import_post_images (post_id, position, file, thumb) VALUES (?, ?, ?, ?)",
        )
        .bind(id)
        .bind(pos as i64)
        .bind(&s.file)
        .bind(&s.thumb)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(true)
}

#[derive(Debug, Clone, Default, Serialize, sqlx::FromRow)]
pub struct Counts {
    pub total: i64,
    /// Waiting for the assistant.
    pub pending: i64,
    /// Drafts waiting for review.
    pub drafted: i64,
    pub not_recipe: i64,
    pub approved: i64,
    pub skipped: i64,
    pub merged: i64,
}

pub async fn counts(db: &Db) -> Result<Counts> {
    Ok(sqlx::query_as(
        "SELECT count(*) AS total, \
           coalesce(sum(status = 'pending'), 0) AS pending, \
           coalesce(sum(status = 'drafted' AND deleted_at IS NULL), 0) AS drafted, \
           coalesce(sum(status = 'not_recipe' AND deleted_at IS NULL), 0) AS not_recipe, \
           coalesce(sum(status = 'approved' AND deleted_at IS NULL), 0) AS approved, \
           coalesce(sum(status = 'skipped' AND deleted_at IS NULL), 0) AS skipped, \
           coalesce(sum(status = 'merged' AND deleted_at IS NULL), 0) AS merged \
         FROM import_posts",
    )
    .fetch_one(db)
    .await?)
}

// ---------------------------------------------------------------------------
// Batches

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct PendingPost {
    pub id: i64,
    pub caption: String,
    pub posted_at: Option<i64>,
    pub images: i64,
    pub videos: i64,
}

#[derive(Debug, Clone)]
pub struct Batch {
    pub id: String,
    pub posts: Vec<PendingPost>,
}

/// Pending posts that are not in the open batch.
pub async fn remaining_after(db: &Db, batch_id: Option<&str>) -> Result<i64> {
    Ok(sqlx::query_scalar(
        "SELECT count(*) FROM import_posts p WHERE p.status = 'pending' AND NOT EXISTS \
         (SELECT 1 FROM import_batch_posts b WHERE b.post_id = p.id AND b.batch_id = ?)",
    )
    .bind(batch_id.unwrap_or(""))
    .fetch_one(db)
    .await?)
}

async fn batch_posts(
    tx: &mut sqlx::Transaction<'static, sqlx::Sqlite>,
    batch_id: &str,
) -> Result<Vec<PendingPost>> {
    Ok(sqlx::query_as(
        "SELECT p.id, p.caption, p.posted_at, p.videos, \
           (SELECT count(*) FROM import_post_images i WHERE i.post_id = p.id) AS images \
         FROM import_batch_posts b JOIN import_posts p ON p.id = b.post_id \
         WHERE b.batch_id = ? ORDER BY p.posted_at, p.id",
    )
    .bind(batch_id)
    .fetch_all(&mut **tx)
    .await?)
}

/// The open batch, or a new one with up to `limit` pending posts (oldest
/// first). `None` when nothing is pending.
pub async fn open_batch(db: &Db, limit: i64) -> Result<Option<Batch>> {
    let mut tx = begin_write(db).await?;
    let open: Option<String> = sqlx::query_scalar(
        "SELECT id FROM import_batches WHERE submitted_at IS NULL ORDER BY created_at LIMIT 1",
    )
    .fetch_optional(&mut *tx)
    .await?;
    if let Some(id) = open {
        let posts = batch_posts(&mut tx, &id).await?;
        // Posts can only leave 'pending' through this batch, but stay safe:
        // a batch whose posts are gone is closed and a new one is made.
        if !posts.is_empty() {
            tx.commit().await?;
            return Ok(Some(Batch { id, posts }));
        }
        sqlx::query("UPDATE import_batches SET submitted_at = ? WHERE id = ?")
            .bind(now())
            .bind(&id)
            .execute(&mut *tx)
            .await?;
    }
    let ids: Vec<i64> = sqlx::query_scalar(
        "SELECT id FROM import_posts WHERE status = 'pending' ORDER BY posted_at, id LIMIT ?",
    )
    .bind(limit)
    .fetch_all(&mut *tx)
    .await?;
    if ids.is_empty() {
        tx.commit().await?;
        return Ok(None);
    }
    let id = format!("b_{}", random_token(12));
    sqlx::query("INSERT INTO import_batches (id, created_at) VALUES (?, ?)")
        .bind(&id)
        .bind(now())
        .execute(&mut *tx)
        .await?;
    for p in &ids {
        sqlx::query("INSERT INTO import_batch_posts (batch_id, post_id) VALUES (?, ?)")
            .bind(&id)
            .bind(p)
            .execute(&mut *tx)
            .await?;
    }
    let posts = batch_posts(&mut tx, &id).await?;
    tx.commit().await?;
    Ok(Some(Batch { id, posts }))
}

/// What a submission did. Stored with the batch, so a repeated submit
/// returns the same.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Outcome {
    pub drafts_created: i64,
    pub not_recipes: i64,
    pub recipe_ids: Vec<i64>,
}

pub enum BatchState {
    Unknown,
    Submitted(Outcome),
    Open(Vec<i64>),
}

pub async fn batch_state(db: &Db, batch_id: &str) -> Result<BatchState> {
    let row: Option<(Option<i64>, Option<String>)> =
        sqlx::query_as("SELECT submitted_at, outcome FROM import_batches WHERE id = ?")
            .bind(batch_id)
            .fetch_optional(db)
            .await?;
    Ok(match row {
        None => BatchState::Unknown,
        Some((Some(_), outcome)) => BatchState::Submitted(
            outcome
                .and_then(|o| serde_json::from_str(&o).ok())
                .unwrap_or(Outcome {
                    drafts_created: 0,
                    not_recipes: 0,
                    recipe_ids: Vec::new(),
                }),
        ),
        Some((None, _)) => BatchState::Open(
            sqlx::query_scalar("SELECT post_id FROM import_batch_posts WHERE batch_id = ?")
                .bind(batch_id)
                .fetch_all(db)
                .await?,
        ),
    })
}

/// Store the checked results of a batch in one transaction: drafts become
/// recipes (taking over the post's photos), other posts are marked. Returns
/// the outcome and the photos of non-recipe posts, to be removed. `None` if
/// the batch was submitted meanwhile.
pub async fn submit(db: &Db, batch_id: &str, checked: &[Checked]) -> Result<Option<Outcome>> {
    let t = now();
    let mut tx = begin_write(db).await?;
    let open: Option<i64> = sqlx::query_scalar(
        "SELECT count(*) FROM import_batches WHERE id = ? AND submitted_at IS NULL",
    )
    .bind(batch_id)
    .fetch_optional(&mut *tx)
    .await?;
    if open != Some(1) {
        return Ok(None);
    }
    let mut outcome = Outcome {
        drafts_created: 0,
        not_recipes: 0,
        recipe_ids: Vec::new(),
    };
    for c in checked {
        let (key, posted_at): (String, Option<i64>) =
            sqlx::query_as("SELECT source_key, posted_at FROM import_posts WHERE id = ?")
                .bind(c.post_id)
                .fetch_one(&mut *tx)
                .await?;
        match &c.recipe {
            Some(input) => {
                let origin = recipes::Origin {
                    instagram: true,
                    post_id: Some(key),
                    url: None,
                    posted_at,
                };
                let rid = recipes::create_in(&mut tx, input, &origin).await?;
                sqlx::query(
                    "INSERT INTO recipe_images (recipe_id, position, file, thumb) \
                     SELECT ?, position, file, thumb FROM import_post_images WHERE post_id = ?",
                )
                .bind(rid)
                .bind(c.post_id)
                .execute(&mut *tx)
                .await?;
                sqlx::query("DELETE FROM import_post_images WHERE post_id = ?")
                    .bind(c.post_id)
                    .execute(&mut *tx)
                    .await?;
                sqlx::query(
                    "UPDATE import_posts SET status = 'drafted', recipe_id = ?, note = ?, \
                     updated_at = ? WHERE id = ?",
                )
                .bind(rid)
                .bind(&c.reason)
                .bind(t)
                .bind(c.post_id)
                .execute(&mut *tx)
                .await?;
                outcome.drafts_created += 1;
                outcome.recipe_ids.push(rid);
            }
            // The photos stay with the post: a chef may still turn it into a
            // draft (see the skipped posts page) or delete it for good.
            None => {
                sqlx::query(
                    "UPDATE import_posts SET status = 'not_recipe', note = ?, updated_at = ? \
                     WHERE id = ?",
                )
                .bind(&c.reason)
                .bind(t)
                .bind(c.post_id)
                .execute(&mut *tx)
                .await?;
                outcome.not_recipes += 1;
            }
        }
    }
    sqlx::query("UPDATE import_batches SET submitted_at = ?, outcome = ? WHERE id = ?")
        .bind(t)
        .bind(serde_json::to_string(&outcome)?)
        .bind(batch_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(Some(outcome))
}

// ---------------------------------------------------------------------------
// Review

/// A draft from the import, waiting for a chef.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct ReviewItem {
    pub recipe_id: i64,
    pub title: String,
    pub servings: i64,
    pub thumb: Option<String>,
    pub photos: i64,
    pub ingredients: i64,
    pub steps: i64,
    pub caption: String,
    pub posted_at: Option<i64>,
}

pub async fn review_list(db: &Db, limit: i64) -> Result<Vec<ReviewItem>> {
    Ok(sqlx::query_as(
        "SELECT r.id AS recipe_id, r.title, r.servings, \
           (SELECT thumb FROM recipe_images i WHERE i.recipe_id = r.id ORDER BY position, id LIMIT 1) AS thumb, \
           (SELECT count(*) FROM recipe_images i WHERE i.recipe_id = r.id) AS photos, \
           (SELECT count(*) FROM ingredients g WHERE g.recipe_id = r.id) AS ingredients, \
           (SELECT count(*) FROM steps s WHERE s.recipe_id = r.id) AS steps, \
           coalesce(p.caption, '') AS caption, r.posted_at \
         FROM recipes r LEFT JOIN import_posts p ON p.recipe_id = r.id \
         WHERE r.status = 'draft' AND r.source = 'instagram' AND r.deleted_at IS NULL \
         ORDER BY r.posted_at, r.id LIMIT ?",
    )
    .bind(limit)
    .fetch_all(db)
    .await?)
}

pub async fn review_count(db: &Db) -> Result<i64> {
    Ok(sqlx::query_scalar(
        "SELECT count(*) FROM recipes \
         WHERE status = 'draft' AND source = 'instagram' AND deleted_at IS NULL",
    )
    .fetch_one(db)
    .await?)
}

/// Titles of all other recipes, for duplicate suggestions.
pub async fn titles(db: &Db) -> Result<Vec<(i64, String, String)>> {
    Ok(sqlx::query_as(
        "SELECT id, title, status FROM recipes WHERE deleted_at IS NULL \
             ORDER BY title COLLATE NOCASE",
    )
    .fetch_all(db)
    .await?)
}

async fn set_post_status(db: &Db, recipe_id: i64, status: &str, target: i64) -> Result<()> {
    sqlx::query(
        "UPDATE import_posts SET status = ?, recipe_id = ?, updated_at = ? \
         WHERE recipe_id = ? AND status = 'drafted'",
    )
    .bind(status)
    .bind(target)
    .bind(now())
    .bind(recipe_id)
    .execute(db)
    .await?;
    Ok(())
}

/// A draft was published (by the review or by saving the form).
pub async fn approved(db: &Db, recipe_id: i64) -> Result<()> {
    set_post_status(db, recipe_id, "approved", recipe_id).await
}

/// Publish a draft.
pub async fn approve(db: &Db, recipe_id: i64) -> Result<()> {
    recipes::set_status(db, recipe_id, recipes::Status::Published).await?;
    approved(db, recipe_id).await
}

/// Drop a draft; its post is marked skipped and gets the draft's photos back,
/// so it can still become a draft later. Returns the photos to remove (only
/// those of a draft that did not come from an imported post).
pub async fn skip(db: &Db, recipe_id: i64) -> Result<Vec<Stored>> {
    let mut tx = begin_write(db).await?;
    let post: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM import_posts WHERE recipe_id = ? AND status = 'drafted'",
    )
    .bind(recipe_id)
    .fetch_optional(&mut *tx)
    .await?;
    if let Some(post) = post {
        sqlx::query(
            "INSERT INTO import_post_images (post_id, position, file, thumb) \
             SELECT ?, position, file, thumb FROM recipe_images WHERE recipe_id = ?",
        )
        .bind(post)
        .bind(recipe_id)
        .execute(&mut *tx)
        .await?;
        sqlx::query("DELETE FROM recipe_images WHERE recipe_id = ?")
            .bind(recipe_id)
            .execute(&mut *tx)
            .await?;
        sqlx::query(
            "UPDATE import_posts SET status = 'skipped', recipe_id = NULL, updated_at = ? \
             WHERE id = ?",
        )
        .bind(now())
        .bind(post)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    recipes::delete(db, recipe_id).await
}

// ---------------------------------------------------------------------------
// Skipped posts: not a recipe, or a discarded draft

/// A post that did not become a recipe.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct SkippedPost {
    pub id: i64,
    /// `not_recipe` or `skipped`.
    pub status: String,
    pub caption: String,
    /// The assistant's reason why it is not a recipe.
    pub note: String,
    pub posted_at: Option<i64>,
    pub thumb: Option<String>,
    pub photos: i64,
}

const SKIPPED: &str = "status IN ('not_recipe', 'skipped') AND deleted_at IS NULL";

const SKIPPED_COLS: &str = "p.id, p.status, p.caption, p.note, p.posted_at, \
    (SELECT thumb FROM import_post_images i WHERE i.post_id = p.id ORDER BY position, id LIMIT 1) AS thumb, \
    (SELECT count(*) FROM import_post_images i WHERE i.post_id = p.id) AS photos";

/// Skipped posts, newest first.
pub async fn skipped_list(db: &Db, limit: i64) -> Result<Vec<SkippedPost>> {
    Ok(sqlx::query_as(sql!(
        "SELECT {SKIPPED_COLS} FROM import_posts p WHERE {SKIPPED} \
         ORDER BY p.posted_at DESC, p.id DESC LIMIT ?"
    ))
    .bind(limit)
    .fetch_all(db)
    .await?)
}

pub async fn skipped_post(db: &Db, id: i64) -> Result<Option<SkippedPost>> {
    Ok(sqlx::query_as(sql!(
        "SELECT {SKIPPED_COLS} FROM import_posts p WHERE p.id = ? AND {SKIPPED}"
    ))
    .bind(id)
    .fetch_optional(db)
    .await?)
}

pub async fn skipped_count(db: &Db) -> Result<i64> {
    Ok(
        sqlx::query_scalar(sql!("SELECT count(*) FROM import_posts WHERE {SKIPPED}"))
            .fetch_one(db)
            .await?,
    )
}

/// Turn a skipped post into a draft with its photos. `None` if the post is
/// not (or no longer) a skipped one.
pub async fn to_draft(db: &Db, post_id: i64, input: &recipes::RecipeInput) -> Result<Option<i64>> {
    let mut tx = begin_write(db).await?;
    let post: Option<(String, Option<i64>)> = sqlx::query_as(sql!(
        "SELECT source_key, posted_at FROM import_posts WHERE id = ? AND {SKIPPED}"
    ))
    .bind(post_id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((key, posted_at)) = post else {
        return Ok(None);
    };
    let origin = recipes::Origin {
        instagram: true,
        post_id: Some(key),
        url: None,
        posted_at,
    };
    let rid = recipes::create_in(&mut tx, input, &origin).await?;
    sqlx::query(
        "INSERT INTO recipe_images (recipe_id, position, file, thumb) \
         SELECT ?, position, file, thumb FROM import_post_images WHERE post_id = ?",
    )
    .bind(rid)
    .bind(post_id)
    .execute(&mut *tx)
    .await?;
    sqlx::query("DELETE FROM import_post_images WHERE post_id = ?")
        .bind(post_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "UPDATE import_posts SET status = 'drafted', recipe_id = ?, updated_at = ? WHERE id = ?",
    )
    .bind(rid)
    .bind(now())
    .bind(post_id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Some(rid))
}

/// Delete a skipped post for good: its caption and photos go, a marker stays
/// so the next import of the same export skips it. Returns the photos to
/// remove, or `None` if the post is not a skipped one.
pub async fn delete_post(db: &Db, post_id: i64) -> Result<Option<Vec<Stored>>> {
    let mut tx = begin_write(db).await?;
    let n = sqlx::query(sql!(
        "UPDATE import_posts SET deleted_at = ?, caption = '', note = '', updated_at = ? \
         WHERE id = ? AND {SKIPPED}"
    ))
    .bind(now())
    .bind(now())
    .bind(post_id)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if n == 0 {
        return Ok(None);
    }
    let imgs: Vec<(String, String)> =
        sqlx::query_as("DELETE FROM import_post_images WHERE post_id = ? RETURNING file, thumb")
            .bind(post_id)
            .fetch_all(&mut *tx)
            .await?;
    tx.commit().await?;
    Ok(Some(
        imgs.into_iter()
            .map(|(file, thumb)| Stored { file, thumb })
            .collect(),
    ))
}

/// A skipped post of an earlier import whose photos were removed (dished
/// before 0.4.0 did not keep them): its id, so a new import of the same
/// export can bring the photos back.
pub async fn missing_photos(db: &Db, key: &str) -> Result<Option<i64>> {
    Ok(sqlx::query_scalar(sql!(
        "SELECT p.id FROM import_posts p WHERE p.source_key = ? AND {SKIPPED} \
         AND NOT EXISTS (SELECT 1 FROM import_post_images i WHERE i.post_id = p.id)"
    ))
    .bind(key)
    .fetch_optional(db)
    .await?)
}

/// Attach restored photos to such a post. `false` if it has photos meanwhile
/// (the caller then removes the files).
pub async fn restore_photos(db: &Db, post_id: i64, images: &[Stored]) -> Result<bool> {
    let mut tx = begin_write(db).await?;
    let has: i64 = sqlx::query_scalar("SELECT count(*) FROM import_post_images WHERE post_id = ?")
        .bind(post_id)
        .fetch_one(&mut *tx)
        .await?;
    if has > 0 {
        return Ok(false);
    }
    for (pos, s) in images.iter().enumerate() {
        sqlx::query(
            "INSERT INTO import_post_images (post_id, position, file, thumb) VALUES (?, ?, ?, ?)",
        )
        .bind(post_id)
        .bind(pos as i64)
        .bind(&s.file)
        .bind(&s.thumb)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(true)
}

/// Merge a draft into an existing recipe: its photos are appended to the
/// target, the draft is deleted and its post points at the target.
pub async fn merge(db: &Db, draft: i64, target: i64) -> Result<bool> {
    if draft == target || recipes::get(db, target).await?.is_none() {
        return Ok(false);
    }
    let mut tx = begin_write(db).await?;
    let offset: i64 = sqlx::query_scalar(
        "SELECT coalesce(max(position) + 1, 0) FROM recipe_images WHERE recipe_id = ?",
    )
    .bind(target)
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query(
        "UPDATE recipe_images SET recipe_id = ?, position = position + ? WHERE recipe_id = ?",
    )
    .bind(target)
    .bind(offset)
    .bind(draft)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "UPDATE import_posts SET status = 'merged', recipe_id = ?, updated_at = ? \
         WHERE recipe_id = ? AND status = 'drafted'",
    )
    .bind(target)
    .bind(now())
    .bind(draft)
    .execute(&mut *tx)
    .await?;
    sqlx::query("DELETE FROM recipes WHERE id = ? AND status = 'draft'")
        .bind(draft)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(true)
}

// ---------------------------------------------------------------------------
// Duplicates

fn title_words(t: &str) -> Vec<String> {
    let mut w: Vec<String> = t
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.chars().count() >= 3)
        .filter(|w| {
            !matches!(
                *w,
                "mit" | "und" | "the" | "and" | "with" | "aus" | "vom" | "von"
            )
        })
        .map(str::to_string)
        .collect();
    w.sort();
    w.dedup();
    w
}

/// Do two titles name the same dish? Same significant words, or most of
/// them ("Pasta al limone" ~ "Cremige Pasta al Limone").
pub fn similar_titles(a: &str, b: &str) -> bool {
    let (wa, wb) = (title_words(a), title_words(b));
    if wa.is_empty() || wb.is_empty() {
        return a.trim().eq_ignore_ascii_case(b.trim());
    }
    let common = wa.iter().filter(|w| wb.contains(w)).count();
    let smaller = wa.len().min(wb.len());
    let union = wa.len() + wb.len() - common;
    common == smaller || common * 2 >= union
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn similar_titles_are_found() {
        assert!(similar_titles("Pasta al limone", "Cremige Pasta al Limone"));
        assert!(similar_titles("Käsespätzle", "käsespätzle"));
        assert!(similar_titles(
            "Ofengemüse mit Feta",
            "Ofengemüse mit Feta und Kichererbsen"
        ));
        assert!(!similar_titles("Pasta al limone", "Pasta arrabbiata"));
        assert!(!similar_titles("Linsensuppe", "Kürbissuppe"));
        assert!(!similar_titles(
            "Chili sin carne",
            "Chili con carne mit Reis und Salat"
        ));
    }
}
