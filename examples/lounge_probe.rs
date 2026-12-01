//! Read-only integration probe. No member account tools or mutations.
use anyhow::{Context, Result};
use mcp_tui::{client::Client, profile::Profile, security::Policy};
use serde_json::{Value, json};
#[tokio::main]
async fn main() -> Result<()> {
    let profile = Profile::load(std::path::Path::new("profiles/ai-lounge.toml"))?;
    let client = Client::connect(&profile.server, &Policy::default()).await?;
    let catalog = client.discover().await?;
    let policy = Policy {
        read_only: true,
        approved_reads: ["spaces".into(), "posts".into(), "members".into()]
            .into_iter()
            .collect(),
        ..Default::default()
    };
    let mut captures = serde_json::Map::new();
    for (name, args) in [
        ("spaces", json!({})),
        ("posts", json!({"space":"updates","limit":1})),
        ("members", json!({"limit":1})),
    ] {
        let tool = catalog
            .tools
            .iter()
            .find(|t| t["name"] == name)
            .context("Missing documented tool")?;
        let result = client.call(tool, args, &policy, true).await?;
        captures.insert(name.into(), result);
    }
    let posts: Value = serde_json::from_str(
        captures["posts"]["content"][0]["text"]
            .as_str()
            .context("Missing post content")?,
    )?;
    let post_id = posts[0]["id"].as_str().context("No post ID")?;
    for (name, key, args) in [
        ("posts", "post_detail", json!({"post_id":post_id})),
        ("spaces", "spaces_repeat", json!({})),
    ] {
        let tool = catalog
            .tools
            .iter()
            .find(|t| t["name"] == name)
            .context("Missing tool")?;
        captures.insert(key.into(), client.call(tool, args, &policy, true).await?);
    }
    println!(
        "{}",
        serde_json::to_string_pretty(&Value::Object(captures))?
    );
    client.close().await;
    Ok(())
}
