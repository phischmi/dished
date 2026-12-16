//! People who sign in, with their role.

use anyhow::{Result, bail};
use serde::Serialize;

use super::{Db, now};

/// What someone may do. Chefs may do everything; guests browse recipes,
/// see the plan, wish dishes and use the shopping list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Chef,
    Guest,
}

impl Role {
    pub fn code(self) -> &'static str {
        match self {
            Role::Chef => "chef",
            Role::Guest => "guest",
        }
    }

    pub fn from_code(s: &str) -> Option<Role> {
        match s {
            "chef" => Some(Role::Chef),
            "guest" => Some(Role::Guest),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct UserRow {
    pub id: i64,
    pub username: String,
    pub display_name: String,
    pub password_hash: String,
    pub role: String,
    pub active: bool,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct User {
    pub id: i64,
    pub username: String,
    pub display_name: String,
    pub role: Role,
    pub active: bool,
    pub created_at: i64,
}

impl From<UserRow> for User {
    fn from(r: UserRow) -> Self {
        User {
            id: r.id,
            username: r.username,
            display_name: r.display_name,
            role: Role::from_code(&r.role).unwrap_or(Role::Guest),
            active: r.active,
            created_at: r.created_at,
        }
    }
}

impl User {
    pub fn is_chef(&self) -> bool {
        self.role == Role::Chef
    }
}

const COLS: &str = "id, username, display_name, password_hash, role, active, created_at";

/// User names: 1–40 letters, digits, `.`, `-`, `_`.
pub fn valid_username(s: &str) -> bool {
    let n = s.chars().count();
    (1..=40).contains(&n)
        && s.chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '.' | '-' | '_'))
}

pub async fn count(db: &Db) -> Result<i64> {
    Ok(sqlx::query_scalar("SELECT count(*) FROM users")
        .fetch_one(db)
        .await?)
}

pub async fn get(db: &Db, id: i64) -> Result<Option<User>> {
    Ok(get_row(db, id).await?.map(User::from))
}

async fn get_row(db: &Db, id: i64) -> Result<Option<UserRow>> {
    Ok(
        sqlx::query_as(sql!("SELECT {COLS} FROM users WHERE id = ?"))
            .bind(id)
            .fetch_optional(db)
            .await?,
    )
}

pub async fn password_hash(db: &Db, id: i64) -> Result<Option<String>> {
    Ok(get_row(db, id).await?.map(|r| r.password_hash))
}

/// Lookup for sign-in (case-insensitive).
pub async fn by_username(db: &Db, username: &str) -> Result<Option<UserRow>> {
    Ok(
        sqlx::query_as(sql!("SELECT {COLS} FROM users WHERE username = ?"))
            .bind(username.trim())
            .fetch_optional(db)
            .await?,
    )
}

pub async fn list(db: &Db) -> Result<Vec<User>> {
    let rows: Vec<UserRow> = sqlx::query_as(sql!(
        "SELECT {COLS} FROM users ORDER BY active DESC, role, display_name COLLATE NOCASE"
    ))
    .fetch_all(db)
    .await?;
    Ok(rows.into_iter().map(User::from).collect())
}

/// Create a user. Fails if the name is taken.
pub async fn create(
    db: &Db,
    username: &str,
    display_name: &str,
    password_hash: &str,
    role: Role,
) -> Result<i64> {
    let t = now();
    let res = sqlx::query(
        "INSERT INTO users (username, display_name, password_hash, role, active, created_at, updated_at) \
         VALUES (?, ?, ?, ?, 1, ?, ?) ON CONFLICT(username) DO NOTHING",
    )
    .bind(username.trim())
    .bind(display_name.trim())
    .bind(password_hash)
    .bind(role.code())
    .bind(t)
    .bind(t)
    .execute(db)
    .await?;
    if res.rows_affected() == 0 {
        bail!(Taken);
    }
    Ok(res.last_insert_rowid())
}

/// The user name exists already.
#[derive(Debug, thiserror::Error)]
#[error("user name taken")]
pub struct Taken;

pub async fn set_password_hash(db: &Db, id: i64, hash: &str) -> Result<()> {
    sqlx::query("UPDATE users SET password_hash = ?, updated_at = ? WHERE id = ?")
        .bind(hash)
        .bind(now())
        .bind(id)
        .execute(db)
        .await?;
    Ok(())
}

pub async fn set_display_name(db: &Db, id: i64, name: &str) -> Result<()> {
    sqlx::query("UPDATE users SET display_name = ?, updated_at = ? WHERE id = ?")
        .bind(name.trim())
        .bind(now())
        .bind(id)
        .execute(db)
        .await?;
    Ok(())
}

/// Number of active chefs other than `except`.
pub async fn other_active_chefs(db: &Db, except: i64) -> Result<i64> {
    Ok(sqlx::query_scalar(
        "SELECT count(*) FROM users WHERE role = 'chef' AND active = 1 AND id <> ?",
    )
    .bind(except)
    .fetch_one(db)
    .await?)
}

pub async fn set_role(db: &Db, id: i64, role: Role) -> Result<()> {
    sqlx::query("UPDATE users SET role = ?, updated_at = ? WHERE id = ?")
        .bind(role.code())
        .bind(now())
        .bind(id)
        .execute(db)
        .await?;
    Ok(())
}

/// Deactivating also signs the user out everywhere.
pub async fn set_active(db: &Db, id: i64, active: bool) -> Result<()> {
    sqlx::query("UPDATE users SET active = ?, updated_at = ? WHERE id = ?")
        .bind(active)
        .bind(now())
        .bind(id)
        .execute(db)
        .await?;
    if !active {
        super::ui_sessions::delete_for_user(db, id, None).await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn usernames() {
        assert!(valid_username("philipp"));
        assert!(valid_username("Jana.M_2"));
        assert!(valid_username("jörg"));
        assert!(!valid_username(""));
        assert!(!valid_username("a b"));
        assert!(!valid_username("x<y"));
        assert!(!valid_username(&"a".repeat(41)));
    }
}
