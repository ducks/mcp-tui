//! Inspect advertised schemas only. Does not invoke tools or read account records.
use anyhow::{Context, Result};
use mcp_tui::{client::Client, profile::Profile, security::Policy};
#[tokio::main]
async fn main() -> Result<()> {
    let path = std::env::args()
        .nth(1)
        .context("Usage: discover <profile-path>")?;
    let profile = Profile::load(std::path::Path::new(&path))?;
    let client = Client::connect(&profile.server, &Policy::default()).await?;
    let catalog = client.discover().await?;
    println!("{}", serde_json::to_string_pretty(&catalog.tools)?);
    client.close().await;
    Ok(())
}
