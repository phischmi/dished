//! Key/value settings: household settings, and internal values under
//! `meta:<key>`.

use anyhow::Result;

use super::Db;

pub async fn get_meta(db: &Db, key: &str) -> Result<Option<String>> {
    get(db, &format!("meta:{key}")).await
}

pub async fn set_meta(db: &Db, key: &str, value: &str) -> Result<()> {
    set(db, &format!("meta:{key}"), value).await
}

async fn get(db: &Db, key: &str) -> Result<Option<String>> {
    Ok(
        sqlx::query_scalar("SELECT value FROM settings WHERE key = ?")
            .bind(key)
            .fetch_optional(db)
            .await?,
    )
}

async fn set(db: &Db, key: &str, value: &str) -> Result<()> {
    sqlx::query(
        "INSERT INTO settings (key, value) VALUES (?, ?) \
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
    )
    .bind(key)
    .bind(value)
    .execute(db)
    .await?;
    Ok(())
}

/// Household settings, edited by a chef.
#[derive(Debug, Clone, PartialEq)]
pub struct Household {
    /// Servings cooked by default when the plan says nothing else.
    pub default_servings: i64,
    /// Ingredients everybody has at home; left out of the shopping list.
    pub staples: Vec<String>,
    /// Days deleted recipes stay in the trash.
    pub trash_days: i64,
}

/// Limits of the trash period, in days.
pub const TRASH_DAYS: std::ops::RangeInclusive<i64> = 1..=365;

/// German defaults, since the recipes are German; the list is editable.
pub const DEFAULT_STAPLES: &[&str] = &[
    "Salz",
    "Pfeffer",
    "Öl",
    "Olivenöl",
    "Rapsöl",
    "Sonnenblumenöl",
    "Wasser",
    "Zucker",
    "Essig",
];

impl Default for Household {
    fn default() -> Self {
        Household {
            default_servings: 2,
            staples: DEFAULT_STAPLES.iter().map(|s| s.to_string()).collect(),
            trash_days: 30,
        }
    }
}

/// Split a comma- or newline-separated staple list.
pub fn parse_staples(s: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for part in s.split([',', '\n', ';']) {
        let p = part.split_whitespace().collect::<Vec<_>>().join(" ");
        if !p.is_empty() && !out.iter().any(|o| o.eq_ignore_ascii_case(&p)) {
            out.push(p);
        }
    }
    out
}

pub async fn household(db: &Db) -> Result<Household> {
    let d = Household::default();
    Ok(Household {
        default_servings: get(db, "default_servings")
            .await?
            .and_then(|v| v.parse().ok())
            .filter(|v: &i64| (1..=50).contains(v))
            .unwrap_or(d.default_servings),
        staples: match get(db, "staples").await? {
            Some(v) => parse_staples(&v),
            None => d.staples,
        },
        trash_days: get(db, "trash_days")
            .await?
            .and_then(|v| v.parse().ok())
            .filter(|v| TRASH_DAYS.contains(v))
            .unwrap_or(d.trash_days),
    })
}

pub async fn save_household(db: &Db, h: &Household) -> Result<()> {
    set(db, "default_servings", &h.default_servings.to_string()).await?;
    set(db, "trash_days", &h.trash_days.to_string()).await?;
    set(db, "staples", &h.staples.join(", ")).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn staple_lists() {
        assert_eq!(
            parse_staples("Salz, Pfeffer\n  Olivenöl ;salz,, "),
            vec!["Salz", "Pfeffer", "Olivenöl"]
        );
    }
}
