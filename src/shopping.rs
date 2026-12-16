//! The shopping list as a service: generating it from the plan, telling open
//! pages about changes (server-sent events), and the seam for exporting it
//! to another app later.

use std::{future::Future, pin::Pin, sync::Arc};

use anyhow::Result;
use chrono::NaiveDate;
use tokio::sync::watch;

use crate::{
    db::{self, Db},
    planning::{Planned, servings_for, shopping_lines},
    units::{Category, Unit},
};

/// Wakes every open shopping page when the list changes. The value is a
/// counter; subscribers only care that it changed.
#[derive(Clone)]
pub struct Live {
    tx: Arc<watch::Sender<u64>>,
}

impl Default for Live {
    fn default() -> Self {
        Self {
            tx: Arc::new(watch::channel(0).0),
        }
    }
}

impl Live {
    pub fn notify(&self) {
        self.tx.send_modify(|v| *v = v.wrapping_add(1));
    }

    pub fn subscribe(&self) -> watch::Receiver<u64> {
        self.tx.subscribe()
    }
}

/// One line as handed to an export.
#[derive(Debug, Clone)]
pub struct ExportItem {
    pub name: String,
    /// "500 g", "2", or empty.
    pub amount: String,
    pub category: Category,
    pub checked: bool,
}

/// Where the shopping list can be mirrored to, e.g. Bring! through Home
/// Assistant's shopping list integration. Nothing implements it yet; an
/// implementation would be configured from the environment and called after
/// each change.
pub trait ShoppingExport: Send + Sync {
    fn name(&self) -> &'static str;
    fn export<'a>(
        &'a self,
        items: &'a [ExportItem],
    ) -> Pin<Box<dyn Future<Output = Result<()>> + Send + 'a>>;
}

/// Hand the current list to the configured export, if any. Failures are
/// logged; the list in dished stays the source of truth.
pub async fn export(db: &Db, target: Option<&Arc<dyn ShoppingExport>>) {
    let Some(target) = target else { return };
    let items = match db::shopping::list(db).await {
        Ok(items) => items,
        Err(e) => {
            tracing::warn!(error = ?e, "reading shopping list for export");
            return;
        }
    };
    let items: Vec<ExportItem> = items
        .iter()
        .filter(|i| !i.is_staple)
        .map(|i| ExportItem {
            name: i.name.clone(),
            amount: i
                .quantity
                .map(|q| {
                    let u = i.unit();
                    let n = crate::units::format_quantity(q, u);
                    if matches!(u, Unit::None) {
                        n
                    } else {
                        format!("{n} {}", u.code())
                    }
                })
                .unwrap_or_default(),
            category: i.category(),
            checked: i.checked,
        })
        .collect();
    if let Err(e) = target.export(&items).await {
        tracing::warn!(target = target.name(), error = ?e, "shopping list export failed");
    }
}

/// Generate the list from the plan between `from` and `to` (inclusive).
/// Returns the number of planned meals it was made from.
pub async fn generate(db: &Db, from: NaiveDate, to: NaiveDate) -> Result<usize> {
    let household = db::settings::household(db).await?;
    let entries = db::plan::entries(db, from, to).await?;
    let mut planned = Vec::new();
    for e in &entries {
        let Some(full) = db::recipes::full(db, e.recipe_id).await? else {
            continue;
        };
        planned.push(Planned {
            title: full.recipe.title.clone(),
            base_servings: full.recipe.servings,
            servings: servings_for(
                e.servings,
                Some(household.default_servings),
                full.recipe.servings,
            ),
            ingredients: full.ingredients,
        });
    }
    let lines = shopping_lines(&planned);
    db::shopping::regenerate(db, &lines).await?;
    db::settings::set_meta(
        db,
        "shopping_range",
        &format!("{}..{}", from.format("%Y-%m-%d"), to.format("%Y-%m-%d")),
    )
    .await?;
    Ok(entries.len())
}

/// The days the list was last generated for.
pub async fn range(db: &Db) -> Result<Option<(NaiveDate, NaiveDate)>> {
    let Some(v) = db::settings::get_meta(db, "shopping_range").await? else {
        return Ok(None);
    };
    let parse = |s: &str| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok();
    Ok(v.split_once("..")
        .and_then(|(a, b)| Some((parse(a)?, parse(b)?))))
}
