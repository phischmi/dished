//! Shared application state.

use std::sync::Arc;

use crate::{
    auth::{LoginGuard, oauth::OAuthState},
    config::Config,
    db::Db,
    images::Images,
    import::Importer,
    shopping::{Live, ShoppingExport},
};

#[derive(Clone)]
pub struct AppState {
    pub db: Db,
    pub cfg: Arc<Config>,
    pub login: Arc<LoginGuard>,
    pub images: Images,
    pub oauth: Arc<OAuthState>,
    pub importer: Arc<Importer>,
    /// Wakes open shopping pages.
    pub shopping: Live,
    /// Mirror of the shopping list in another app (none yet).
    pub shopping_export: Option<Arc<dyn ShoppingExport>>,
}

impl AppState {
    pub fn new(db: Db, cfg: Arc<Config>) -> anyhow::Result<Self> {
        Ok(Self {
            images: Images::new(cfg.image_dir()),
            login: Arc::default(),
            oauth: Arc::new(OAuthState::new()?),
            importer: Arc::default(),
            shopping: Live::default(),
            shopping_export: None,
            db,
            cfg,
        })
    }
}

impl AppState {
    /// Delete the recipes whose time in the trash is over, with their photos;
    /// returns how many.
    pub async fn purge_trash(&self) -> anyhow::Result<i64> {
        let days = crate::db::settings::household(&self.db).await?.trash_days;
        let before = crate::db::now() - days * 86_400;
        let (n, files) = crate::db::recipes::purge(&self.db, None, before).await?;
        self.images.remove(&files).await;
        if n > 0 {
            tracing::info!(recipes = n, "trash: deleted for good");
        }
        Ok(n)
    }
}
