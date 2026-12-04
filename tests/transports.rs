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

#[tokio::test]
async fn progress_is_correlated_sanitized_and_closure_observable() {
    let mut p = Profile::load(std::path::Path::new("profiles/mock-library.toml")).unwrap();
    p.server
        .args
        .extend(["--feedback".into(), "--disconnect-after-call".into()]);
    let policy = Policy {
        allow_stdio: true,
        approved_reads: ["shelves".into()].into_iter().collect(),
        ..Default::default()
    };
    let client = Client::connect(&p.server, &policy).await.unwrap();
    let catalog = client.discover().await.unwrap();
    let tool = catalog
        .tools
        .iter()
        .find(|t| t["name"] == "shelves")
        .unwrap();
    let (feedback, mut updates) = tokio::sync::watch::channel(None);
    let call = client.call_with_progress(tool, json!({}), &policy, false, Some(feedback));
    let observe = async {
        updates.changed().await.unwrap();
        let matched = updates.borrow().clone().unwrap();
        assert!(
            matched
                .message
                .as_ref()
                .unwrap()
                .starts_with("Fixture working")
        );
        assert_eq!(matched.progress, 1.0);
        assert_eq!(matched.total, Some(2.0));
        assert!(!matched.message.unwrap().contains('\x1b'));
    };
    let (result, _) = tokio::time::timeout(std::time::Duration::from_secs(5), async {
        tokio::join!(call, observe)
    })
    .await
    .unwrap();
    assert!(result.is_ok());
    tokio::time::timeout(std::time::Duration::from_secs(3), async {
        while !client.is_closed() {
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    client.close().await;
}

#[tokio::test]
async fn timed_out_progress_call_sends_cancellation_without_retry() {
    let temp = tempfile::tempdir().unwrap();
    let log = temp.path().join("notifications");
    let calls = temp.path().join("calls");
    let mut p = Profile::load(std::path::Path::new("profiles/mock-library.toml")).unwrap();
    p.server.timeout_seconds = 3;
    p.server.args.extend([
        "--feedback".into(),
        "--feedback-delay".into(),
        "4".into(),
        "--notification-log".into(),
        log.display().to_string(),
        "--call-log".into(),
        calls.display().to_string(),
    ]);
    let policy = Policy {
        allow_stdio: true,
        approved_reads: ["shelves".into()].into_iter().collect(),
        ..Default::default()
    };
    let client = Client::connect(&p.server, &policy).await.unwrap();
    let catalog = client.discover().await.unwrap();
    let tool = catalog
        .tools
        .iter()
        .find(|t| t["name"] == "shelves")
        .unwrap();
    let (feedback, _) = tokio::sync::watch::channel(None);
    let error = client
        .call_with_progress(tool, json!({}), &policy, false, Some(feedback))
        .await
        .unwrap_err();
    assert!(error.to_string().contains("timed out"));
    tokio::time::timeout(std::time::Duration::from_secs(3), async {
        loop {
            if std::fs::read_to_string(&log)
                .unwrap_or_default()
                .contains("notifications/cancelled")
            {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(std::fs::read_to_string(calls).unwrap(), "shelves\n");
    client.close().await;
}
