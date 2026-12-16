use std::{sync::Arc, time::Duration};

use anyhow::{Context, Result};
use dished::{app::AppState, config::Config, db, web};
use tracing::info;
use tracing_subscriber::{EnvFilter, fmt, prelude::*};

fn init_logging(json: bool) {
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("info,tower_http=info,sqlx=warn"));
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

    let app = web::router(state);
    let listener = tokio::net::TcpListener::bind(cfg.bind)
        .await
        .with_context(|| format!("binding {}", cfg.bind))?;
    info!(addr = %cfg.bind, "listening");
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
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
