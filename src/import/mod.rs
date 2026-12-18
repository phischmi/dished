//! Instagram import: read an export (uploaded ZIP or a ZIP/folder in the
//! import folder), store every new post with its photos as `pending`, and
//! leave the reading of the captions to the assistant (MCP tools in
//! [`crate::mcp`]). There is no LLM inside the app.
//!
//! Importing is idempotent: a post whose key is known is skipped, so the
//! same or a newer export can be imported again.

pub mod drafts;
pub mod instagram;
pub mod source;

use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

use anyhow::Result;
use serde::Serialize;

use crate::{app::AppState, db};

/// Why a whole import failed. Shown translated in the UI.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub enum Failure {
    /// Neither a ZIP file nor a folder could be read.
    Unreadable(String),
    /// No `posts_*.json` in the export (HTML export, or the wrong file).
    NoPosts,
}

/// State of the current or last import run.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Job {
    pub running: bool,
    /// File or folder name.
    pub source: String,
    pub posts_seen: usize,
    pub new_posts: usize,
    /// Posts imported before (skipped).
    pub known: usize,
    /// Skipped posts of an earlier import that got their photos back.
    pub restored: usize,
    pub photos: usize,
    pub videos: usize,
    /// Media that could not be read or stored (see `errors`).
    pub media_failed: usize,
    /// First problems, for the log on the page (technical detail).
    pub errors: Vec<String>,
    pub failure: Option<Failure>,
    pub started_at: i64,
    pub finished_at: Option<i64>,
}

const MAX_ERRORS: usize = 20;

impl Job {
    fn error(&mut self, msg: String) {
        tracing::warn!(%msg, "import problem");
        if self.errors.len() < MAX_ERRORS {
            self.errors.push(msg);
        }
    }
}

/// One import at a time; the page polls [`Importer::status`].
#[derive(Default)]
pub struct Importer {
    job: Mutex<Option<Job>>,
}

impl Importer {
    pub fn status(&self) -> Option<Job> {
        self.job.lock().unwrap().clone()
    }

    pub fn running(&self) -> bool {
        self.job.lock().unwrap().as_ref().is_some_and(|j| j.running)
    }

    /// Start importing in the background. `false` if an import is running.
    /// With `delete_after`, the file is removed afterwards (browser uploads).
    pub fn start(
        self: &Arc<Self>,
        state: AppState,
        path: PathBuf,
        label: String,
        delete_after: bool,
    ) -> bool {
        {
            let mut job = self.job.lock().unwrap();
            if job.as_ref().is_some_and(|j| j.running) {
                return false;
            }
            *job = Some(Job {
                running: true,
                source: label,
                started_at: db::now(),
                ..Job::default()
            });
        }
        let me = self.clone();
        tokio::spawn(async move {
            let res = me.run(&state, &path).await;
            if let Err(e) = &res {
                tracing::error!(error = ?e, "import failed");
            }
            // A post that was read is known from now on, so a re-run of the
            // same upload would add nothing: the file can go either way.
            if delete_after && let Err(e) = tokio::fs::remove_file(&path).await {
                tracing::warn!(error = %e, "could not remove uploaded export");
            }
            let mut job = me.job.lock().unwrap();
            if let Some(j) = job.as_mut() {
                if let Err(e) = res {
                    j.failure.get_or_insert(Failure::Unreadable(e.to_string()));
                }
                j.running = false;
                j.finished_at = Some(db::now());
                tracing::info!(
                    source = %j.source, new = j.new_posts, known = j.known,
                    photos = j.photos, videos = j.videos, "import finished"
                );
            }
        });
        true
    }

    fn update(&self, f: impl FnOnce(&mut Job)) {
        if let Some(j) = self.job.lock().unwrap().as_mut() {
            f(j);
        }
    }

    /// Import synchronously (the background task, and tests).
    pub async fn run(&self, state: &AppState, path: &Path) -> Result<()> {
        if self.job.lock().unwrap().is_none() {
            *self.job.lock().unwrap() = Some(Job {
                running: true,
                started_at: db::now(),
                ..Job::default()
            });
        }
        let path = path.to_path_buf();
        let opened = tokio::task::spawn_blocking(move || -> Result<_> {
            let src = source::Source::open(&path)?;
            let files = src.posts_files();
            Ok((src, files))
        })
        .await?;
        let (src, files) = match opened {
            Ok(v) => v,
            Err(e) => {
                self.update(|j| j.failure = Some(Failure::Unreadable(format!("{e:#}"))));
                return Ok(());
            }
        };
        if files.is_empty() {
            self.update(|j| j.failure = Some(Failure::NoPosts));
            return Ok(());
        }
        let src = Arc::new(Mutex::new(src));
        for file in files {
            let s2 = src.clone();
            let f2 = file.clone();
            let posts = tokio::task::spawn_blocking(move || -> Result<_> {
                let bytes = s2.lock().unwrap().read(&f2)?;
                instagram::parse_posts(&bytes)
            })
            .await?;
            let posts = match posts {
                Ok(p) => p,
                Err(e) => {
                    self.update(|j| j.error(format!("{file}: {e:#}")));
                    continue;
                }
            };
            for post in posts {
                self.import_post(state, &src, post).await?;
            }
        }
        Ok(())
    }

    async fn import_post(
        &self,
        state: &AppState,
        src: &Arc<Mutex<source::Source>>,
        post: instagram::Post,
    ) -> Result<()> {
        self.update(|j| j.posts_seen += 1);
        if db::imports::exists(&state.db, &post.key).await? {
            self.update(|j| j.known += 1);
            if let Some(id) = db::imports::missing_photos(&state.db, &post.key).await? {
                self.restore_photos(state, src, &post, id).await?;
            }
            return Ok(());
        }
        let stored = self.store_photos(state, src, &post).await?;
        let n = stored.len();
        if db::imports::insert_post(&state.db, &post, &stored).await? {
            self.update(|j| {
                j.new_posts += 1;
                j.photos += n;
                j.videos += post.videos;
                j.media_failed += post.other;
            });
        } else {
            state.images.remove(&stored).await;
            self.update(|j| j.known += 1);
        }
        Ok(())
    }

    /// A post skipped in an earlier import lost its photos (dished before
    /// 0.4.0 removed them): take them from this export again.
    async fn restore_photos(
        &self,
        state: &AppState,
        src: &Arc<Mutex<source::Source>>,
        post: &instagram::Post,
        post_id: i64,
    ) -> Result<()> {
        if post.images.is_empty() {
            return Ok(());
        }
        let stored = self.store_photos(state, src, post).await?;
        if stored.is_empty() {
            return Ok(());
        }
        let n = stored.len();
        if db::imports::restore_photos(&state.db, post_id, &stored).await? {
            self.update(|j| {
                j.restored += 1;
                j.photos += n;
            });
        } else {
            state.images.remove(&stored).await;
        }
        Ok(())
    }

    async fn store_photos(
        &self,
        state: &AppState,
        src: &Arc<Mutex<source::Source>>,
        post: &instagram::Post,
    ) -> Result<Vec<crate::images::Stored>> {
        let mut stored = Vec::new();
        for uri in &post.images {
            let s2 = src.clone();
            let u2 = uri.clone();
            let bytes = tokio::task::spawn_blocking(move || s2.lock().unwrap().read(&u2)).await?;
            let saved = match bytes {
                Ok(b) => state.images.save(b).await,
                Err(e) => Err(e),
            };
            match saved {
                Ok(s) => stored.push(s),
                Err(e) => self.update(|j| {
                    j.media_failed += 1;
                    j.error(format!("{uri}: {e:#}"));
                }),
            }
        }
        Ok(stored)
    }
}

/// Exports in the import folder that can be imported: ZIP files and
/// folders (not hidden ones such as `.uploads`).
pub fn folder_entries(dir: &Path) -> Vec<String> {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<String> = rd
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            let ft = e.file_type().ok()?;
            let ok = !name.starts_with('.')
                && (ft.is_dir() || (ft.is_file() && name.to_ascii_lowercase().ends_with(".zip")));
            ok.then_some(name)
        })
        .collect();
    out.sort();
    out
}

/// Resolve a name from [`folder_entries`] safely.
pub fn folder_entry(dir: &Path, name: &str) -> Option<PathBuf> {
    folder_entries(dir)
        .into_iter()
        .find(|n| n == name)
        .map(|n| dir.join(n))
}
