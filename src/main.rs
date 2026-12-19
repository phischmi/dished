use std::{sync::Arc, time::Duration};

use anyhow::{Context, Result};
use dished::{app::AppState, config::Config, db, web};
use tokio_util::sync::CancellationToken;
use tracing::info;
use tracing_subscriber::{EnvFilter, fmt, prelude::*};

fn init_logging(json: bool) {
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("info,tower_http=info,sqlx=warn,rmcp=warn"));
    let registry = tracing_subscriber::registry().with(filter);
    if json {
        registry
            .with(
                fmt::layer()
                    .json()
                    .flatten_event(true)
                    .with_current_span(false),
            )
            .init();
    } else {
        registry.with(fmt::layer().compact()).init();
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    dished::util::init_crypto();
    match std::env::args().nth(1).as_deref() {
        None | Some("serve") => serve().await,
        Some("healthcheck") => healthcheck().await,
        Some("reset-password") => reset_password().await,
        Some("--version" | "-V" | "version") => {
            println!("dished {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        Some(other) => {
            eprintln!(
                "unknown command {other:?}. Usage: dished [serve|healthcheck|reset-password <user>|version]"
            );
            std::process::exit(2);
        }
    }
}

/// Give a user a new random password and sign them out everywhere – for
/// when nobody who could do it in the UI remembers theirs.
async fn reset_password() -> Result<()> {
    let Some(username) = std::env::args().nth(2) else {
        eprintln!("Usage: dished reset-password <user name>");
        std::process::exit(2);
    };
    let cfg = Config::from_env()?;
    let db = db::connect(&cfg.database_url).await?;
    let pw = dished::auth::random_password();
    dished::auth::reset_password(&db, &username, &pw).await?;
    println!("New password for {username}: {pw}\nAll their browsers were signed out.");
    Ok(())
}

/// Used as Docker HEALTHCHECK (the runtime image has no curl).
async fn healthcheck() -> Result<()> {
    let port = std::env::var("DISHED_BIND")
        .ok()
        .and_then(|b| b.rsplit(':').next().map(str::to_string))
        .unwrap_or_else(|| "8080".into());
    let resp = reqwest::Client::builder()
        .timeout(Duration::from_secs(4))
        .build()?
        .get(format!("http://127.0.0.1:{port}/healthz"))
        .send()
        .await
        .context("health endpoint not reachable")?;
    if resp.status().is_success() {
        Ok(())
    } else {
        anyhow::bail!("unhealthy: HTTP {}", resp.status())
    }
}

async fn serve() -> Result<()> {
    let cfg = Arc::new(Config::from_env()?);
    init_logging(cfg.log_json);
    info!(version = env!("CARGO_PKG_VERSION"), public_url = %cfg.base(), "starting dished");

    if !cfg.database_url.contains(":memory:") {
        std::fs::create_dir_all(&cfg.data_dir).ok();
    }
    web::views::set_timezone(cfg.timezone);
    let db = db::connect(&cfg.database_url).await?;
    let state = AppState::new(db, cfg.clone())?;
    state.images.ensure_dir().await?;
    if dished::auth::needs_setup(&state.db).await? {
        state.login.setup_code(&cfg.base());
    }

    tokio::fs::create_dir_all(cfg.import_dir().join(".uploads"))
        .await
        .ok();
    // Leftovers of uploads interrupted by a restart.
    if let Ok(mut rd) = tokio::fs::read_dir(cfg.import_dir().join(".uploads")).await {
        while let Ok(Some(e)) = rd.next_entry().await {
            let _ = tokio::fs::remove_file(e.path()).await;
        }
    }
    {
        let db = state.db.clone();
        tokio::spawn(async move {
            loop {
                if let Err(e) = db::oauth::prune(&db).await {
                    tracing::warn!(error = ?e, "pruning OAuth tokens failed");
                }
                tokio::time::sleep(Duration::from_secs(6 * 3600)).await;
            }
        });
    }
    {
        let state = state.clone();
        tokio::spawn(async move {
            loop {
                if let Err(e) = state.purge_trash().await {
                    tracing::warn!(error = ?e, "emptying the trash failed");
                }
                tokio::time::sleep(Duration::from_secs(3600)).await;
            }
        });
    }

    let shutdown = CancellationToken::new();
    let app = web::router(state, shutdown.clone());
    let listener = tokio::net::TcpListener::bind(cfg.bind)
        .await
        .with_context(|| format!("binding {}", cfg.bind))?;
    info!(addr = %cfg.bind, "listening");
    axum::serve(listener, app)
        .with_graceful_shutdown(async move {
            shutdown_signal().await;
            // Ends open MCP streams so the server can stop.
            shutdown.cancel();
        })
        .await?;
    info!("bye");
    Ok(())
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let term = async {
        if let Ok(mut s) = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            s.recv().await;
        }
    };
    #[cfg(not(unix))]
    let term = std::future::pending::<()>();
    tokio::select! { _ = ctrl_c => {}, _ = term => {} }
    info!("shutting down");
}
