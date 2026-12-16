//! Shared application state.

use std::sync::Arc;

use crate::{auth::LoginGuard, config::Config, db::Db, images::Images};

#[derive(Clone)]
pub struct AppState {
    pub db: Db,
    pub cfg: Arc<Config>,
    pub login: Arc<LoginGuard>,
    pub images: Images,
}

impl AppState {
    pub fn new(db: Db, cfg: Arc<Config>) -> anyhow::Result<Self> {
        Ok(Self {
            images: Images::new(cfg.image_dir()),
            login: Arc::default(),
            db,
            cfg,
        })
    }
}
