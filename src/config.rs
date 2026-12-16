//! Configuration from environment variables (`DISHED_*`).

use std::{env, net::SocketAddr, path::PathBuf, time::Duration};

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
    /// Optional static bearer token accepted on `/mcp` in addition to OAuth.
    pub mcp_static_token: Option<Secret>,
    /// Allowed OAuth redirect URIs (exact match).
    pub oauth_redirect_uris: Vec<String>,
    /// Additionally allow loopback redirect URIs (e.g. Claude Code).
    pub oauth_allow_loopback: bool,
    pub access_token_ttl: Duration,
    pub refresh_token_ttl: Duration,
    /// Largest Instagram export accepted by the browser upload.
    pub import_max_bytes: u64,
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
        let mcp_static_token = var("DISHED_MCP_TOKEN");
        if let Some(t) = &mcp_static_token
            && t.len() < 32
        {
            bail!("DISHED_MCP_TOKEN must be at least 32 characters long");
        }
        let oauth_redirect_uris = var("DISHED_OAUTH_REDIRECT_URIS")
            .unwrap_or_else(|| {
                "https://claude.ai/api/mcp/auth_callback,https://claude.com/api/mcp/auth_callback"
                    .into()
            })
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        Ok(Self {
            bind,
            data_dir,
            database_url,
            public_url,
            log_json,
            timezone,
            mcp_static_token: mcp_static_token.map(Secret),
            oauth_redirect_uris,
            oauth_allow_loopback: parse_var("DISHED_OAUTH_ALLOW_LOOPBACK", false)?,
            access_token_ttl: Duration::from_secs(parse_var("DISHED_ACCESS_TOKEN_TTL_SECS", 3600)?),
            refresh_token_ttl: Duration::from_secs(
                parse_var::<u64>("DISHED_REFRESH_TOKEN_TTL_DAYS", 180)? * 86_400,
            ),
            import_max_bytes: parse_var::<u64>("DISHED_IMPORT_MAX_MB", 4096)? * 1024 * 1024,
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
            mcp_static_token: None,
            oauth_redirect_uris: vec!["https://claude.ai/api/mcp/auth_callback".into()],
            oauth_allow_loopback: false,
            access_token_ttl: Duration::from_secs(3600),
            refresh_token_ttl: Duration::from_secs(180 * 86_400),
            import_max_bytes: 64 * 1024 * 1024,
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

    /// Folder for Instagram exports: ZIP files or unpacked folders placed
    /// here can be imported from the UI. Uploads go to its `.uploads`.
    pub fn import_dir(&self) -> PathBuf {
        self.data_dir.join("import")
    }

    /// The canonical MCP resource URL (`<public>/mcp`).
    pub fn mcp_resource(&self) -> String {
        format!("{}/mcp", self.base())
    }

    /// Host values accepted by the MCP transport's DNS-rebinding protection.
    pub fn mcp_allowed_hosts(&self) -> Vec<String> {
        let mut hosts = vec![
            "localhost".to_string(),
            "127.0.0.1".to_string(),
            "::1".to_string(),
        ];
        if let Some(h) = self.public_url.host_str() {
            hosts.push(h.to_string());
            if let Some(p) = self.public_url.port() {
                hosts.push(format!("{h}:{p}"));
            }
        }
        hosts
    }
}
