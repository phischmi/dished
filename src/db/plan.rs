//! The weekly plan, wishes and the assistant's plan proposals.

use std::collections::HashMap;

use anyhow::Result;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

use super::{Db, begin_write, now};
use crate::planning::Candidate;

fn ymd(d: NaiveDate) -> String {
    d.format("%Y-%m-%d").to_string()
}

// ---------------------------------------------------------------------------
// Plan entries

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Entry {
    pub id: i64,
    pub day: String,
    pub recipe_id: i64,
    pub title: String,
    pub servings: Option<i64>,
    pub recipe_servings: i64,
    pub thumb: Option<String>,
    pub note: String,
}

/// Entries from `from` to `to` (inclusive), by day.
pub async fn entries(db: &Db, from: NaiveDate, to: NaiveDate) -> Result<Vec<Entry>> {
    Ok(sqlx::query_as(
        "SELECT e.id, e.day, e.recipe_id, r.title, e.servings, r.servings AS recipe_servings, \
           (SELECT thumb FROM recipe_images i WHERE i.recipe_id = r.id ORDER BY position, id LIMIT 1) AS thumb, \
           e.note \
         FROM plan_entries e JOIN recipes r ON r.id = e.recipe_id \
         WHERE r.deleted_at IS NULL AND e.day BETWEEN ? AND ? ORDER BY e.day, e.position, e.id",
    )
    .bind(ymd(from))
    .bind(ymd(to))
    .fetch_all(db)
    .await?)
}

/// Put a recipe on a day. Open wishes for it become `planned`.
pub async fn add(
    db: &Db,
    day: NaiveDate,
    recipe_id: i64,
    servings: Option<i64>,
    user_id: Option<i64>,
) -> Result<i64> {
    let mut tx = begin_write(db).await?;
    let t = now();
    let day = ymd(day);
    let pos: i64 =
        sqlx::query_scalar("SELECT coalesce(max(position) + 1, 0) FROM plan_entries WHERE day = ?")
            .bind(&day)
            .fetch_one(&mut *tx)
            .await?;
    let id = sqlx::query(
        "INSERT INTO plan_entries (day, position, recipe_id, servings, created_by, created_at) \
         VALUES (?, ?, ?, ?, ?, ?)",
    )
    .bind(&day)
    .bind(pos)
    .bind(recipe_id)
    .bind(servings)
    .bind(user_id)
    .bind(t)
    .execute(&mut *tx)
    .await?
    .last_insert_rowid();
    sqlx::query(
        "UPDATE wishes SET status = 'planned', plan_day = ?, planned_at = ? \
         WHERE recipe_id = ? AND status = 'open'",
    )
    .bind(&day)
    .bind(t)
    .bind(recipe_id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(id)
}

/// Remove an entry; returns its day.
pub async fn remove(db: &Db, id: i64) -> Result<Option<String>> {
    Ok(
        sqlx::query_scalar("DELETE FROM plan_entries WHERE id = ? RETURNING day")
            .bind(id)
            .fetch_optional(db)
            .await?,
    )
}

/// The last day up to `today` a recipe was in the plan.
pub async fn last_cooked(db: &Db, recipe_id: i64, today: NaiveDate) -> Result<Option<NaiveDate>> {
    let d: Option<String> =
        sqlx::query_scalar("SELECT max(day) FROM plan_entries WHERE recipe_id = ? AND day <= ?")
            .bind(recipe_id)
            .bind(ymd(today))
            .fetch_one(db)
            .await?;
    Ok(d.and_then(|d| NaiveDate::parse_from_str(&d, "%Y-%m-%d").ok()))
}

/// Upcoming days a recipe is planned on (from `today`).
pub async fn upcoming(db: &Db, recipe_id: i64, today: NaiveDate) -> Result<Vec<NaiveDate>> {
    let days: Vec<String> = sqlx::query_scalar(
        "SELECT DISTINCT day FROM plan_entries WHERE recipe_id = ? AND day >= ? ORDER BY day",
    )
    .bind(recipe_id)
    .bind(ymd(today))
    .fetch_all(db)
    .await?;
    Ok(days
        .iter()
        .filter_map(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d").ok())
        .collect())
}

/// Every published recipe with what the recommendations need.
pub async fn candidates(db: &Db, today: NaiveDate) -> Result<Vec<Candidate>> {
    let rows: Vec<(i64, String, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT r.id, r.title, \
           (SELECT group_concat(tag, ',') FROM recipe_tags t WHERE t.recipe_id = r.id), \
           (SELECT max(day) FROM plan_entries e WHERE e.recipe_id = r.id AND e.day <= ?) \
         FROM recipes r WHERE r.status = 'published' AND r.deleted_at IS NULL",
    )
    .bind(ymd(today))
    .fetch_all(db)
    .await?;
    let mut wishes: HashMap<i64, Vec<String>> = HashMap::new();
    for w in open_wishes(db).await? {
        wishes.insert(w.recipe_id, w.names());
    }
    Ok(rows
        .into_iter()
        .map(|(id, title, tags, last)| Candidate {
            recipe_id: id,
            title,
            tags: tags
                .unwrap_or_default()
                .split(',')
                .filter(|t| !t.is_empty())
                .map(str::to_string)
                .collect(),
            last_cooked: last.and_then(|d| NaiveDate::parse_from_str(&d, "%Y-%m-%d").ok()),
            wished_by: wishes.remove(&id).unwrap_or_default(),
        })
        .collect())
}

/// Tags of the recipes planned in a range.
pub async fn tags_between(db: &Db, from: NaiveDate, to: NaiveDate) -> Result<Vec<String>> {
    Ok(sqlx::query_scalar(
        "SELECT DISTINCT t.tag FROM plan_entries e JOIN recipe_tags t ON t.recipe_id = e.recipe_id \
         WHERE e.day BETWEEN ? AND ?",
    )
    .bind(ymd(from))
    .bind(ymd(to))
    .fetch_all(db)
    .await?)
}

// ---------------------------------------------------------------------------
// Wishes

/// Open wishes of a recipe, grouped.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct WishGroup {
    pub recipe_id: i64,
    pub title: String,
    pub thumb: Option<String>,
    /// Display names, comma-separated.
    pub wished_by: String,
    /// User ids, comma-separated.
    pub user_ids: String,
}

impl WishGroup {
    pub fn names(&self) -> Vec<String> {
        self.wished_by.split(',').map(str::to_string).collect()
    }

    pub fn by(&self, user_id: i64) -> bool {
        self.user_ids
            .split(',')
            .any(|u| u.parse::<i64>().ok() == Some(user_id))
    }
}

pub async fn open_wishes(db: &Db) -> Result<Vec<WishGroup>> {
    Ok(sqlx::query_as(
        "SELECT w.recipe_id, r.title, \
           (SELECT thumb FROM recipe_images i WHERE i.recipe_id = r.id ORDER BY position, id LIMIT 1) AS thumb, \
           group_concat(u.display_name, ',') AS wished_by, \
           group_concat(u.id, ',') AS user_ids \
         FROM wishes w JOIN recipes r ON r.id = w.recipe_id JOIN users u ON u.id = w.user_id \
         WHERE w.status = 'open' AND r.status = 'published' AND r.deleted_at IS NULL \
         GROUP BY w.recipe_id ORDER BY min(w.created_at)",
    )
    .fetch_all(db)
    .await?)
}

/// Display names of the open wishes for a recipe, and whether `user_id` is
/// among them.
pub async fn wishes_for(db: &Db, recipe_id: i64, user_id: i64) -> Result<(Vec<String>, bool)> {
    let rows: Vec<(i64, String)> = sqlx::query_as(
        "SELECT u.id, u.display_name FROM wishes w JOIN users u ON u.id = w.user_id \
         WHERE w.recipe_id = ? AND w.status = 'open' ORDER BY w.created_at",
    )
    .bind(recipe_id)
    .fetch_all(db)
    .await?;
    let mine = rows.iter().any(|(id, _)| *id == user_id);
    Ok((rows.into_iter().map(|(_, n)| n).collect(), mine))
}

pub async fn wish(db: &Db, recipe_id: i64, user_id: i64) -> Result<()> {
    sqlx::query(
        "INSERT INTO wishes (recipe_id, user_id, created_at) VALUES (?, ?, ?) \
         ON CONFLICT DO NOTHING",
    )
    .bind(recipe_id)
    .bind(user_id)
    .bind(now())
    .execute(db)
    .await?;
    Ok(())
}

/// Withdraw one's own open wish.
pub async fn unwish(db: &Db, recipe_id: i64, user_id: i64) -> Result<()> {
    sqlx::query("DELETE FROM wishes WHERE recipe_id = ? AND user_id = ? AND status = 'open'")
        .bind(recipe_id)
        .bind(user_id)
        .execute(db)
        .await?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Proposals

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ProposedEntry {
    pub day: NaiveDate,
    pub recipe_id: i64,
    pub servings: Option<i64>,
    pub reason: String,
}

#[derive(Debug, Clone)]
pub struct Proposal {
    pub id: i64,
    pub week: NaiveDate,
    pub status: String,
    pub note: String,
    pub entries: Vec<ProposedEntry>,
    pub created_at: i64,
}

#[derive(sqlx::FromRow)]
struct ProposalRow {
    id: i64,
    week: String,
    status: String,
    note: String,
    entries: String,
    created_at: i64,
}

impl From<ProposalRow> for Proposal {
    fn from(r: ProposalRow) -> Self {
        Proposal {
            id: r.id,
            week: NaiveDate::parse_from_str(&r.week, "%Y-%m-%d").unwrap_or_default(),
            status: r.status,
            note: r.note,
            entries: serde_json::from_str(&r.entries).unwrap_or_default(),
            created_at: r.created_at,
        }
    }
}

/// Store a proposal; an open proposal for the same week is replaced.
pub async fn propose(
    db: &Db,
    week: NaiveDate,
    entries: &[ProposedEntry],
    note: &str,
) -> Result<i64> {
    let mut tx = begin_write(db).await?;
    sqlx::query("DELETE FROM plan_proposals WHERE week = ? AND status = 'open'")
        .bind(ymd(week))
        .execute(&mut *tx)
        .await?;
    let id = sqlx::query(
        "INSERT INTO plan_proposals (week, note, entries, created_at) VALUES (?, ?, ?, ?)",
    )
    .bind(ymd(week))
    .bind(note)
    .bind(serde_json::to_string(entries)?)
    .bind(now())
    .execute(&mut *tx)
    .await?
    .last_insert_rowid();
    tx.commit().await?;
    Ok(id)
}

pub async fn proposal(db: &Db, id: i64) -> Result<Option<Proposal>> {
    let row: Option<ProposalRow> = sqlx::query_as(
        "SELECT id, week, status, note, entries, created_at FROM plan_proposals WHERE id = ?",
    )
    .bind(id)
    .fetch_optional(db)
    .await?;
    Ok(row.map(Proposal::from))
}

pub async fn open_proposal(db: &Db, week: NaiveDate) -> Result<Option<Proposal>> {
    let row: Option<ProposalRow> = sqlx::query_as(
        "SELECT id, week, status, note, entries, created_at FROM plan_proposals \
         WHERE week = ? AND status = 'open' ORDER BY id DESC LIMIT 1",
    )
    .bind(ymd(week))
    .fetch_optional(db)
    .await?;
    Ok(row.map(Proposal::from))
}

/// Accept or reject an open proposal. `false` if it is no longer open.
pub async fn decide(db: &Db, id: i64, accept: bool, user_id: i64) -> Result<bool> {
    Ok(sqlx::query(
        "UPDATE plan_proposals SET status = ?, decided_at = ?, decided_by = ? \
         WHERE id = ? AND status = 'open'",
    )
    .bind(if accept { "accepted" } else { "rejected" })
    .bind(now())
    .bind(user_id)
    .bind(id)
    .execute(db)
    .await?
    .rows_affected()
        == 1)
}
