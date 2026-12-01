use anyhow::{Result, bail};
use std::collections::BTreeSet;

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
        if !confirmed {
            bail!("Tool execution needs explicit confirmation");
        }
        if self.read_only && !self.approved_reads.contains(name) {
            bail!("Read-only mode: this tool has not been approved as a read operation");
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
