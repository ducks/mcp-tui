use crate::{profile::Server, security::Policy};
use anyhow::{Context, Result, bail};
use rmcp::{
    ClientHandler, ServiceExt,
    model::{
        CallToolRequest, CallToolRequestParams, CancelledNotificationParam, ClientRequest,
        GetPromptRequestParams, ProgressNotificationParam, ReadResourceRequestParams, RequestId,
        ServerResult,
    },
    service::{NotificationContext, Peer, PeerRequestOptions, RoleClient, RunningService},
    transport::{
        StreamableHttpClientTransport, TokioChildProcess, auth::AuthClient,
        streamable_http_client::StreamableHttpClientTransportConfig,
    },
};
use serde_json::{Value, json};
use std::{process::Stdio, time::Duration};

#[derive(Clone)]
struct FeedbackHandler(tokio::sync::broadcast::Sender<ProgressNotificationParam>);
impl ClientHandler for FeedbackHandler {
    async fn on_progress(
        &self,
        mut params: ProgressNotificationParam,
        _: NotificationContext<RoleClient>,
    ) {
        params.message = params
            .message
            .map(|m| crate::security::clean(&m.chars().take(512).collect::<String>()));
        let _ = self.0.send(params);
    }
}
pub struct Client {
    service: RunningService<RoleClient, FeedbackHandler>,
    timeout: Duration,
    server: Server,
    progress: tokio::sync::broadcast::Sender<ProgressNotificationParam>,
}
#[derive(Clone, Debug, Default)]
pub struct Catalog {
    pub info: Value,
    pub tools: Vec<Value>,
    pub resources: Vec<Value>,
    pub templates: Vec<Value>,
    pub prompts: Vec<Value>,
}
impl Client {
    pub async fn connect(server: &Server, policy: &Policy) -> Result<Self> {
        server.validate()?;
        let timeout = Duration::from_secs(server.timeout_seconds);
        let (progress, _) = tokio::sync::broadcast::channel(32);
        let handler = FeedbackHandler(progress.clone());
        let service = tokio::time::timeout(timeout, async {
            match server.transport.as_str() {
                "stdio" => {
                    if !policy.allow_stdio {
                        bail!("Launching a local server requires explicit approval");
                    }
                    let mut command =
                        tokio::process::Command::new(server.command.as_deref().unwrap_or_default());
                    command.args(&server.args).env_clear();
                    for name in ["PATH", "HOME", "USER", "TMPDIR", "SYSTEMROOT"] {
                        if let Some(value) = std::env::var_os(name) {
                            command.env(name, value);
                        }
                    }
                    let (transport, _) = TokioChildProcess::builder(command)
                        .stderr(Stdio::null())
                        .spawn()?;
                    Ok(handler.serve(transport).await?)
                }
                "http" => {
                    let url = server.url.as_deref().unwrap_or_default();
                    let http = reqwest::Client::builder()
                        .redirect(reqwest::redirect::Policy::none())
                        .connect_timeout(Duration::from_secs(10))
                        .build()?;
                    let config = StreamableHttpClientTransportConfig::with_uri(url.to_owned());
                    if server.auth == "oauth" {
                        let mut manager = crate::auth::manager(url).await?;
                        if !manager.initialize_from_store().await? {
                            bail!("Sign in first with: mcp-tui login <profile>");
                        }
                        Ok(handler
                            .serve(StreamableHttpClientTransport::with_client(
                                AuthClient::new(http, manager),
                                config,
                            ))
                            .await?)
                    } else {
                        Ok(handler
                            .serve(StreamableHttpClientTransport::with_client(http, config))
                            .await?)
                    }
                }
                _ => bail!("Unsupported transport"),
            }
        })
        .await
        .context("Connection timed out")??;
        Ok(Self {
            service,
            timeout,
            server: server.clone(),
            progress,
        })
    }
    /// Replace the connection only after a full handshake and discovery succeeds.
    /// No tool invocation is retried, including approved reads.
    pub async fn reconnect(&mut self, policy: &Policy) -> Result<Catalog> {
        self.switch(&self.server.clone(), policy).await
    }
    /// Connect/discover before replacing the old connection. Does not call tools.
    pub async fn switch(&mut self, server: &Server, policy: &Policy) -> Result<Catalog> {
        let replacement = Self::connect(server, policy).await?;
        let catalog = match replacement.discover().await {
            Ok(catalog) => catalog,
            Err(error) => {
                replacement.close().await;
                return Err(error);
            }
        };
        let old = std::mem::replace(self, replacement);
        tokio::spawn(async move {
            old.close().await;
        });
        Ok(catalog)
    }
    pub async fn discover(&self) -> Result<Catalog> {
        tokio::time::timeout(self.timeout, async {
            let info = serde_json::to_value(self.service.peer_info())?;
            let mut catalog = Catalog {
                info: info.clone(),
                ..Default::default()
            };
            if info.pointer("/capabilities/tools").is_some() {
                catalog.tools = self
                    .service
                    .list_all_tools()
                    .await?
                    .into_iter()
                    .map(serde_json::to_value)
                    .collect::<Result<_, _>>()?;
            }
            if info.pointer("/capabilities/resources").is_some() {
                catalog.resources = self
                    .service
                    .list_all_resources()
                    .await?
                    .into_iter()
                    .map(serde_json::to_value)
                    .collect::<Result<_, _>>()?;
                catalog.templates = self
                    .service
                    .list_all_resource_templates()
                    .await?
                    .into_iter()
                    .map(serde_json::to_value)
                    .collect::<Result<_, _>>()?;
            }
            if info.pointer("/capabilities/prompts").is_some() {
                catalog.prompts = self
                    .service
                    .list_all_prompts()
                    .await?
                    .into_iter()
                    .map(serde_json::to_value)
                    .collect::<Result<_, _>>()?;
            }
            Ok::<_, anyhow::Error>(catalog)
        })
        .await
        .context("Discovery timed out")?
    }
    pub fn is_closed(&self) -> bool {
        self.service.is_closed() || self.service.is_transport_closed()
    }
    pub async fn call(
        &self,
        tool: &Value,
        args: Value,
        policy: &Policy,
        confirmed: bool,
    ) -> Result<Value> {
        self.call_with_progress(tool, args, policy, confirmed, None)
            .await
    }
    pub async fn call_with_progress(
        &self,
        tool: &Value,
        args: Value,
        policy: &Policy,
        confirmed: bool,
        feedback: Option<tokio::sync::watch::Sender<Option<ProgressNotificationParam>>>,
    ) -> Result<Value> {
        let name = tool["name"].as_str().context("Tool has no name")?;
        policy.tool(name, confirmed)?;
        crate::schema::validate(&tool["inputSchema"], &args)?;
        let arguments = args
            .as_object()
            .context("Tool arguments must be an object")?
            .clone();
        let params = CallToolRequestParams::new(name.to_owned()).with_arguments(arguments);
        if feedback.is_none() {
            return Ok(serde_json::to_value(
                tokio::time::timeout(self.timeout, self.service.call_tool(params))
                    .await
                    .context("Request timed out; remote effects may still have occurred")??,
            )?);
        }
        let operation = async {
            let mut updates = self.progress.subscribe();
            let handle = self
                .service
                .send_request_with_option(
                    ClientRequest::CallToolRequest(CallToolRequest::new(params)),
                    PeerRequestOptions::default(),
                )
                .await?;
            let mut guard = CancelCall(Some((handle.peer.clone(), handle.id.clone())));
            let token = handle.progress_token.clone();
            let response = handle.await_response();
            tokio::pin!(response);
            let result = loop {
                tokio::select! {
                    result = &mut response => break result,
                    update = updates.recv() => {
                        if let Ok(update) = update && update.progress_token == token
                            && let Some(sender) = &feedback { sender.send_replace(Some(update)); }
                    }
                }
            };
            guard.0 = None;
            match result? {
                ServerResult::CallToolResult(value) => Ok(serde_json::to_value(value)?),
                _ => bail!("Server requested an unsupported tool continuation"),
            }
        };
        tokio::time::timeout(self.timeout, operation)
            .await
            .context("Request timed out; remote effects may still have occurred")?
    }
    pub async fn read(&self, uri: &str) -> Result<Value> {
        let params = serde_json::from_value::<ReadResourceRequestParams>(json!({"uri":uri}))?;
        Ok(serde_json::to_value(
            tokio::time::timeout(self.timeout, self.service.read_resource(params))
                .await
                .context("Resource read timed out")??,
        )?)
    }
    pub async fn prompt(&self, name: &str, args: Value) -> Result<Value> {
        let params = serde_json::from_value::<GetPromptRequestParams>(
            json!({"name":name,"arguments":args}),
        )?;
        Ok(serde_json::to_value(
            tokio::time::timeout(self.timeout, self.service.get_prompt(params))
                .await
                .context("Prompt retrieval timed out")??,
        )?)
    }
    pub async fn close(self) {
        let _ = tokio::time::timeout(self.timeout, self.service.cancel()).await;
    }
}

// Dropping a timed-out/cancelled UI call must still notify the server best-effort.
struct CancelCall(Option<(Peer<RoleClient>, RequestId)>);
impl Drop for CancelCall {
    fn drop(&mut self) {
        if let Some((peer, id)) = self.0.take() {
            tokio::spawn(async move {
                let _ = tokio::time::timeout(
                    Duration::from_secs(1),
                    peer.notify_cancelled(CancelledNotificationParam::new(
                        Some(id),
                        Some("Request cancelled locally".into()),
                    )),
                )
                .await;
            });
        }
    }
}
