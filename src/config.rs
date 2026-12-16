//! Configuration from environment variables (`DISHED_*`).

use std::{env, net::SocketAddr, path::PathBuf};

use anyhow::{Result, bail};
use url::Url;

#[derive(Debug, Clone)]
pub struct Config {
    pub bind: SocketAddr,
    pub data_dir: PathBuf,
    pub database_url: String,
    /// Public base URL without trailing slash, e.g. `https://dished.example.com`.
    pub public_url: Url,
    pub log_json: bool,
    /// Time zone for dates in the UI and for "today" in the plan.
    pub timezone: chrono_tz::Tz,
}

/// A credential that never shows up in `Debug` output or logs.
#[derive(Clone, PartialEq, Eq)]
pub struct Secret(pub String);

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Secret(***)")
    }
}

fn var(name: &str) -> Option<String> {
    env::var(name)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

fn parse_var<T: std::str::FromStr>(name: &str, default: T) -> Result<T>
where
    T::Err: std::fmt::Display,
{
    match var(name) {
        None => Ok(default),
        Some(v) => v
            .parse::<T>()
            .map_err(|e| anyhow::anyhow!("invalid value for {name}: {e}")),
    }
}

impl Config {
    pub fn from_env() -> Result<Self> {
        let bind: SocketAddr = parse_var("DISHED_BIND", "0.0.0.0:8080".parse().unwrap())?;
        let data_dir = PathBuf::from(var("DISHED_DATA_DIR").unwrap_or_else(|| "/data".into()));
        let database_url = var("DISHED_DATABASE_URL")
            .unwrap_or_else(|| format!("sqlite://{}", data_dir.join("dished.db").display()));
        let public_url = match var("DISHED_PUBLIC_URL") {
            Some(u) => Url::parse(u.trim_end_matches('/'))
                .map_err(|e| anyhow::anyhow!("invalid DISHED_PUBLIC_URL: {e}"))?,
            None => Url::parse(&format!("http://localhost:{}", bind.port()))?,
        };
        if public_url.path() != "/" {
            bail!("DISHED_PUBLIC_URL must not contain a path (got {public_url})");
        }
        let log_json = match var("DISHED_LOG_FORMAT").as_deref() {
            None | Some("json") => true,
            Some("pretty") => false,
            Some(other) => bail!("invalid DISHED_LOG_FORMAT {other:?} (json or pretty)"),
        };
        let timezone: chrono_tz::Tz = parse_var("DISHED_TIMEZONE", chrono_tz::Europe::Berlin)?;
        Ok(Self {
            bind,
            data_dir,
            database_url,
            public_url,
            log_json,
            timezone,
        })
    }

    /// Configuration for tests: an explicit database, data in `data_dir`.
    pub fn for_tests(database_url: String, data_dir: PathBuf) -> Self {
        Self {
            bind: "127.0.0.1:0".parse().unwrap(),
            data_dir,
            database_url,
            public_url: Url::parse("http://localhost:8080").unwrap(),
            log_json: false,
            timezone: chrono_tz::Europe::Berlin,
        }
    }

    /// Base URL as string without trailing slash.
    pub fn base(&self) -> String {
        self.public_url.as_str().trim_end_matches('/').to_string()
    }

    /// Cookies get `Secure` when the app is reached over https.
    pub fn secure_cookies(&self) -> bool {
        self.public_url.scheme() == "https"
    }

    /// Where recipe photos (and their thumbnails) are stored.
    pub fn image_dir(&self) -> PathBuf {
        self.data_dir.join("images")
    }
}
