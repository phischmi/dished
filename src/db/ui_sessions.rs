//! Browser sessions of the web UI. Only SHA-256 hashes of cookie values are stored.

use anyhow::Result;

use super::{Db, now};
use crate::util::{random_token, sha256_hex};

/// Sessions expire after this much inactivity.
pub const IDLE_SECS: i64 = 90 * 86_400;
/// `last_used_at` is refreshed at most this often (saves writes on every click).
const TOUCH_SECS: i64 = 3_600;

/// Create a session for a user and return the cookie value.
pub async fn create(db: &Db, user_id: i64, user_agent: Option<&str>) -> Result<String> {
    let token = random_token(32);
    let t = now();
    sqlx::query("DELETE FROM ui_sessions WHERE last_used_at < ?")
        .bind(t - IDLE_SECS)
        .execute(db)
        .await?;
    sqlx::query(
        "INSERT INTO ui_sessions (token_hash, user_id, created_at, last_used_at, user_agent) \
         VALUES (?, ?, ?, ?, ?)",
    )
    .bind(sha256_hex(&token))
    .bind(user_id)
    .bind(t)
    .bind(t)
    .bind(user_agent.map(|u| u.chars().take(200).collect::<String>()))
    .execute(db)
    .await?;
    Ok(token)
}

/// A valid session: whose it is, and whether the idle timer was just reset
/// (so the cookie should be re-issued with a fresh expiry).
#[derive(Debug, Clone, Copy)]
pub struct Valid {
    pub user_id: i64,
    pub refreshed: bool,
}

/// Check a cookie value. Sessions of deactivated users are not valid.
pub async fn validate(db: &Db, token: &str) -> Result<Option<Valid>> {
    let t = now();
    let hash = sha256_hex(token);
    let row: Option<(i64, i64)> = sqlx::query_as(
        "SELECT s.user_id, s.last_used_at FROM ui_sessions s \
         JOIN users u ON u.id = s.user_id \
         WHERE s.token_hash = ? AND u.active = 1",
    )
    .bind(&hash)
    .fetch_optional(db)
    .await?;
    match row {
        Some((user_id, l)) if l >= t - IDLE_SECS => {
            let refreshed = l < t - TOUCH_SECS;
            if refreshed {
                sqlx::query("UPDATE ui_sessions SET last_used_at = ? WHERE token_hash = ?")
                    .bind(t)
                    .bind(&hash)
                    .execute(db)
                    .await?;
            }
            Ok(Some(Valid { user_id, refreshed }))
        }
        _ => Ok(None),
    }
}

pub async fn delete(db: &Db, token: &str) -> Result<()> {
    sqlx::query("DELETE FROM ui_sessions WHERE token_hash = ?")
        .bind(sha256_hex(token))
        .execute(db)
        .await?;
    Ok(())
}

/// Sign out every session of a user except `keep` (if given). Returns how
/// many were removed.
pub async fn delete_for_user(db: &Db, user_id: i64, keep: Option<&str>) -> Result<u64> {
    let keep = keep.map(sha256_hex).unwrap_or_default();
    Ok(
        sqlx::query("DELETE FROM ui_sessions WHERE user_id = ? AND token_hash <> ?")
            .bind(user_id)
            .bind(keep)
            .execute(db)
            .await?
            .rows_affected(),
    )
}

pub async fn count_for_user(db: &Db, user_id: i64) -> Result<i64> {
    Ok(sqlx::query_scalar(
        "SELECT count(*) FROM ui_sessions WHERE user_id = ? AND last_used_at >= ?",
    )
    .bind(user_id)
    .bind(now() - IDLE_SECS)
    .fetch_one(db)
    .await?)
}
