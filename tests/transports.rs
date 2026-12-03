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
    assert_eq!(c.tools.len(), 4);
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
            .is_ok()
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

#[tokio::test]
async fn reconnect_after_server_restart_refreshes_catalog_without_tool_retries() {
    async fn server(port: &str, domain: &str, log: &str) -> (tokio::process::Child, String) {
        let mut child = tokio::process::Command::new("python3")
            .args([
                "examples/mock_server.py",
                "--http",
                port,
                "--domain",
                domain,
                "--call-log",
                log,
            ])
            .stdout(std::process::Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .unwrap();
        let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
        let port = lines.next_line().await.unwrap().unwrap();
        (child, port)
    }
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("calls");
    let log = path.to_str().unwrap();
    let (mut process, port) = server("0", "weather", log).await;
    let config = Server::http(format!("http://127.0.0.1:{port}/mcp"));
    let mut client = Client::connect(&config, &Policy::default()).await.unwrap();
    let catalog = client.discover().await.unwrap();
    client
        .call(
            &catalog.tools[0],
            json!({"city":"Portland"}),
            &Policy::default(),
            true,
        )
        .await
        .unwrap();
    process.kill().await.unwrap();
    process.wait().await.unwrap();
    let (mut restarted, _) = server(&port, "library", log).await;
    let fresh = client.reconnect(&Policy::default()).await.unwrap();
    assert!(fresh.tools.iter().any(|t| t["name"] == "shelves"));
    assert!(!fresh.tools.iter().any(|t| t["name"] == "forecast"));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "forecast\n");
    let shelves = fresh.tools.iter().find(|t| t["name"] == "shelves").unwrap();
    assert!(
        client
            .call(shelves, json!({}), &Policy::default(), true)
            .await
            .is_ok()
    );
    client.close().await;
    restarted.kill().await.unwrap();
}
