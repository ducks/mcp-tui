use anyhow::{Context, Result, bail};
use serde::Deserialize;
use std::collections::BTreeSet;
use std::path::Path;

/// Server text is never interpreted as terminal instructions (including OSC 52).
pub fn clean(text: &str) -> String {
    text.chars()
        .filter(|c| {
            (*c == '\n' || *c == '\t' || !c.is_control())
                && !matches!(*c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
        .collect()
}

#[derive(Default, Clone)]
pub struct Policy {
    pub read_only: bool,
    /// Explicit user approvals for this connection, never populated by profiles.
    pub approved_reads: BTreeSet<String>,
    pub allow_stdio: bool,
}
impl Policy {
    pub fn tool(&self, name: &str, confirmed: bool) -> Result<()> {
        if self.read_only && !self.approved_reads.contains(name) {
            bail!("Read-only mode: this tool has not been approved as a read operation");
        }
        if !confirmed && !self.approved_reads.contains(name) {
            bail!("Tool execution needs explicit confirmation");
        }
        Ok(())
    }
}

pub fn validate_url(value: &str) -> Result<url::Url> {
    let url = url::Url::parse(value)?;
    if !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
        || url.query().is_some()
    {
        bail!("MCP URLs must not contain credentials, query strings or fragments");
    }
    let loopback = matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
    if url.scheme() != "https" && !(url.scheme() == "http" && loopback) {
        bail!("Use HTTPS, or HTTP on a literal loopback address for local development");
    }
    Ok(url)
}

/// User-owned grants, deliberately separate from distributable service profiles.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Permissions {
    pub version: u32,
    #[serde(default)]
    pub servers: Vec<ServerPermissions>,
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ServerPermissions {
    pub url: String,
    pub approved_reads: BTreeSet<String>,
}
impl Permissions {
    pub fn load(path: &Path) -> Result<Self> {
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Self {
                    version: 1,
                    servers: vec![],
                });
            }
            Err(e) => return Err(e).context("Cannot read permissions file"),
        };
        if text.len() > 256 * 1024 {
            bail!("Permissions file exceeds 256 KiB");
        }
        let permissions: Self =
            toml::from_str(&text).map_err(|_| anyhow::anyhow!("Invalid permissions TOML"))?;
        if permissions.version != 1 {
            bail!("Unsupported permissions version");
        }
        let mut urls = BTreeSet::new();
        for server in &permissions.servers {
            validate_url(&server.url)?;
            if !urls.insert(&server.url) {
                bail!("Duplicate server URL in permissions");
            }
            if server
                .approved_reads
                .iter()
                .any(|n| n.is_empty() || n.chars().any(char::is_control))
            {
                bail!("Invalid approved tool name");
            }
        }
        Ok(permissions)
    }
    /// Exact matching: no hostname-only, prefix, wildcard or profile-name grants.
    pub fn reads_for(&self, url: &str) -> BTreeSet<String> {
        self.servers
            .iter()
            .find(|s| s.url == url)
            .map(|s| s.approved_reads.clone())
            .unwrap_or_default()
    }
}
