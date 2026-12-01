use mcp_tui::{
    client::Client,
    profile::{Profile, Server},
    security::Policy,
};
use serde_json::json;
use tokio::io::{AsyncBufReadExt, BufReader};
#[tokio::test]
async fn stdio_discovery_forms_resources_and_write_denial() {
    let p = Profile::load(std::path::Path::new("profiles/mock-library.toml")).unwrap();
    assert!(
        Client::connect(&p.server, &Policy::default())
            .await
            .is_err()
    );
    let policy = Policy {
        allow_stdio: true,
        read_only: true,
        approved_reads: ["shelves".into(), "books".into()].into_iter().collect(),
    };
    let client = Client::connect(&p.server, &policy).await.unwrap();
    let c = client.discover().await.unwrap();
    assert_eq!(c.tools.len(), 3);
    assert_eq!(c.resources.len(), 1);
    assert_eq!(c.templates.len(), 1);
    assert_eq!(c.prompts.len(), 1);
    let shelves = c.tools.iter().find(|t| t["name"] == "shelves").unwrap();
    let response = client
        .call(shelves, json!({}), &policy, true)
        .await
        .unwrap();
    assert_eq!(response["structuredContent"]["items"][0]["key"], "systems");
    let write = c.tools.iter().find(|t| t["name"] == "annotate").unwrap();
    assert!(
        client
            .call(write, json!({"book":"b1","note":"test"}), &policy, true)
            .await
            .is_err()
    );
    assert!(
        client
            .call(shelves, json!({}), &policy, false)
            .await
            .is_err()
    );
    assert!(client.read("fixture://guide").await.unwrap()["contents"].is_array());
    assert!(client.prompt("review", json!({"book":"b1"})).await.unwrap()["messages"].is_array());
    client.close().await;
}
#[tokio::test]
async fn unrelated_server_over_streamable_http() {
    let mut process = tokio::process::Command::new("python3")
        .args([
            "examples/mock_server.py",
            "--http",
            "0",
            "--domain",
            "weather",
        ])
        .stdout(std::process::Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    let mut lines = BufReader::new(process.stdout.take().unwrap()).lines();
    let port = lines.next_line().await.unwrap().unwrap();
    let server = Server::http(format!("http://127.0.0.1:{port}/mcp"));
    let client = Client::connect(&server, &Policy::default()).await.unwrap();
    let c = client.discover().await.unwrap();
    assert_eq!(c.tools.len(), 1);
    let value = client
        .call(
            &c.tools[0],
            json!({"city":"Portland"}),
            &Policy::default(),
            true,
        )
        .await
        .unwrap();
    assert_eq!(value["structuredContent"]["temperature"], 14);
    client.close().await;
    process.kill().await.unwrap();
}
