//! Shared application state.

use std::sync::Arc;

use crate::{
    auth::{LoginGuard, oauth::OAuthState},
    config::Config,
    db::Db,
    images::Images,
    import::Importer,
};

#[derive(Clone)]
pub struct AppState {
    pub db: Db,
    pub cfg: Arc<Config>,
    pub login: Arc<LoginGuard>,
    pub images: Images,
    pub oauth: Arc<OAuthState>,
    pub importer: Arc<Importer>,
}

impl AppState {
    pub fn new(db: Db, cfg: Arc<Config>) -> anyhow::Result<Self> {
        Ok(Self {
            images: Images::new(cfg.image_dir()),
            login: Arc::default(),
            oauth: Arc::new(OAuthState::new()?),
            importer: Arc::default(),
            db,
            cfg,
        })
    }
}
