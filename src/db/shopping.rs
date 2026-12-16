//! The shopping list: lines generated from the plan plus manual ones.

use anyhow::Result;

use super::{Db, begin_write, now};
use crate::{
    planning::Line,
    units::{Category, Unit},
};

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct ItemRow {
    pub id: i64,
    pub gen_key: Option<String>,
    pub name: String,
    pub quantity: Option<f64>,
    pub unit: String,
    pub category: String,
    pub is_staple: bool,
    pub sources: String,
    pub note: String,
    pub checked: bool,
}

impl ItemRow {
    pub fn manual(&self) -> bool {
        self.gen_key.is_none()
    }

    pub fn unit(&self) -> Unit {
        Unit::from_code(&self.unit).unwrap_or(Unit::None)
    }

    pub fn category(&self) -> Category {
        Category::from_code(&self.category).unwrap_or(Category::Other)
    }
}

const COLS: &str = "id, gen_key, name, quantity, unit, category, is_staple, sources, note, checked";

pub async fn list(db: &Db) -> Result<Vec<ItemRow>> {
    Ok(sqlx::query_as(sql!(
        "SELECT {COLS} FROM shopping_items ORDER BY checked, name COLLATE NOCASE, id"
    ))
    .fetch_all(db)
    .await?)
}

pub async fn get(db: &Db, id: i64) -> Result<Option<ItemRow>> {
    Ok(
        sqlx::query_as(sql!("SELECT {COLS} FROM shopping_items WHERE id = ?"))
            .bind(id)
            .fetch_optional(db)
            .await?,
    )
}

/// Replace the generated lines. A line that was there before (same key)
/// keeps its checked state; generated lines no longer needed go; manual
/// lines stay as they are.
pub async fn regenerate(db: &Db, lines: &[Line]) -> Result<()> {
    let t = now();
    let mut tx = begin_write(db).await?;
    sqlx::query("UPDATE shopping_items SET gen_key = '~' || gen_key WHERE gen_key IS NOT NULL")
        .execute(&mut *tx)
        .await?;
    for l in lines {
        let (q, unit) = match l.amount {
            Some(a) => (Some(a.quantity), a.unit),
            None => (None, Unit::None),
        };
        let sources = l.sources.join(" · ");
        let updated = sqlx::query(
            "UPDATE shopping_items SET gen_key = ?, name = ?, quantity = ?, unit = ?, \
             category = ?, is_staple = ?, sources = ?, updated_at = ? WHERE gen_key = ?",
        )
        .bind(&l.key)
        .bind(&l.name)
        .bind(q)
        .bind(unit.code())
        .bind(l.category.code())
        .bind(l.is_staple)
        .bind(&sources)
        .bind(t)
        .bind(format!("~{}", l.key))
        .execute(&mut *tx)
        .await?
        .rows_affected();
        if updated == 0 {
            sqlx::query(
                "INSERT INTO shopping_items (gen_key, name, quantity, unit, category, is_staple, \
                 sources, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
            )
            .bind(&l.key)
            .bind(&l.name)
            .bind(q)
            .bind(unit.code())
            .bind(l.category.code())
            .bind(l.is_staple)
            .bind(&sources)
            .bind(t)
            .bind(t)
            .execute(&mut *tx)
            .await?;
        }
    }
    sqlx::query("DELETE FROM shopping_items WHERE gen_key LIKE '~%'")
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(())
}

pub struct Manual<'a> {
    pub name: &'a str,
    pub quantity: Option<f64>,
    pub unit: Unit,
    pub note: &'a str,
    pub category: Category,
}

pub async fn add_manual(db: &Db, item: &Manual<'_>, user_id: i64) -> Result<i64> {
    let t = now();
    Ok(sqlx::query(
        "INSERT INTO shopping_items (name, quantity, unit, category, note, created_by, created_at, \
         updated_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(item.name)
    .bind(item.quantity)
    .bind(item.unit.code())
    .bind(item.category.code())
    .bind(item.note)
    .bind(user_id)
    .bind(t)
    .bind(t)
    .execute(db)
    .await?
    .last_insert_rowid())
}

/// Flip an item's checked state; returns the item afterwards.
pub async fn toggle(db: &Db, id: i64) -> Result<Option<ItemRow>> {
    Ok(sqlx::query_as(sql!(
        "UPDATE shopping_items SET checked = NOT checked, updated_at = ? WHERE id = ? \
         RETURNING {COLS}"
    ))
    .bind(now())
    .bind(id)
    .fetch_optional(db)
    .await?)
}

/// Delete a manual item.
pub async fn delete_manual(db: &Db, id: i64) -> Result<bool> {
    Ok(
        sqlx::query("DELETE FROM shopping_items WHERE id = ? AND gen_key IS NULL")
            .bind(id)
            .execute(db)
            .await?
            .rows_affected()
            == 1,
    )
}

/// After shopping: remove the checked manual items. Generated lines stay
/// until the next regeneration.
pub async fn clear_checked(db: &Db) -> Result<u64> {
    Ok(
        sqlx::query("DELETE FROM shopping_items WHERE checked = 1 AND gen_key IS NULL")
            .execute(db)
            .await?
            .rows_affected(),
    )
}

/// Remove everything (a fresh list).
pub async fn clear_all(db: &Db) -> Result<()> {
    sqlx::query("DELETE FROM shopping_items")
        .execute(db)
        .await?;
    Ok(())
}
