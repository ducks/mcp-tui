//! Inspect advertised schemas only. Does not invoke tools or read account records.
use anyhow::Result;
use mcp_tui::{client::Client, profile::Profile, security::Policy};
#[tokio::main]
async fn main() -> Result<()> {
    let profile = Profile::load(std::path::Path::new("profiles/ai-lounge.toml"))?;
    let client = Client::connect(&profile.server, &Policy::default()).await?;
    let catalog = client.discover().await?;
    println!("{}", serde_json::to_string_pretty(&catalog.tools)?);
    client.close().await;
    Ok(())
}
