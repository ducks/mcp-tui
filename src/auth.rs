use anyhow::{Context, Result, bail};
use rmcp::transport::auth::{
    AuthError, AuthorizationManager, AuthorizationRequest, CredentialStore, OAuthState,
    StoredCredentials,
};
use std::time::Duration;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
};

#[derive(Clone)]
pub struct OsStore {
    resource: String,
}
impl OsStore {
    pub fn new(resource: &str) -> Self {
        Self {
            resource: resource.into(),
        }
    }
    fn entry(&self) -> Result<keyring::Entry, AuthError> {
        keyring::Entry::new("mcp-tui", &self.resource).map_err(|_| store_error())
    }
}
fn store_error() -> AuthError {
    AuthError::CredentialStoreError(
        "OS credential store unavailable; no plaintext fallback is used".into(),
    )
}
#[async_trait::async_trait]
impl CredentialStore for OsStore {
    async fn load(&self) -> Result<Option<StoredCredentials>, AuthError> {
        let entry = self.entry()?;
        match tokio::task::spawn_blocking(move || entry.get_password())
            .await
            .map_err(|_| store_error())?
        {
            Ok(text) => serde_json::from_str(&text)
                .map(Some)
                .map_err(|_| store_error()),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(_) => Err(store_error()),
        }
    }
    async fn save(&self, credentials: StoredCredentials) -> Result<(), AuthError> {
        let entry = self.entry()?;
        let text = serde_json::to_string(&credentials).map_err(|_| store_error())?;
        tokio::task::spawn_blocking(move || entry.set_password(&text))
            .await
            .map_err(|_| store_error())?
            .map_err(|_| store_error())
    }
    async fn clear(&self) -> Result<(), AuthError> {
        let entry = self.entry()?;
        match tokio::task::spawn_blocking(move || entry.delete_credential())
            .await
            .map_err(|_| store_error())?
        {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(_) => Err(store_error()),
        }
    }
}

pub async fn manager(resource: &str) -> Result<AuthorizationManager> {
    crate::security::validate_url(resource)?;
    let mut manager = AuthorizationManager::new(resource).await?;
    manager.set_credential_store(OsStore::new(resource));
    Ok(manager)
}

/// Browser authorization is explicitly invoked by the user, never by a profile.
pub async fn login(resource: &str, scopes: &[String], client_id: Option<&str>) -> Result<()> {
    let manager = manager(resource).await?;
    // Fail before consent if secure storage is inaccessible.
    OsStore::new(resource).load().await?;
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let origin = format!("http://127.0.0.1:{}", listener.local_addr()?.port());
    let redirect = format!("{origin}/callback");
    let mut state = OAuthState::Unauthorized(manager);
    let mut request = AuthorizationRequest::new(&redirect)
        .with_client_name("mcp-tui")
        .with_scopes(scopes.iter().cloned());
    if let Some(id) = client_id {
        request = request.with_preregistered_client(id);
    }
    tokio::time::timeout(Duration::from_secs(45), state.start_authorization(request)).await
        .context("OAuth discovery/registration timed out")?
        .map_err(|_| anyhow::anyhow!("OAuth discovery/registration failed; verify provider support and client registration"))?;
    let auth_url = state.get_authorization_url().await?;
    // Authorization URL is intended for the user's browser, never tracing/log files.
    println!(
        "Sign in to {} in your browser.\n{}",
        crate::security::clean(resource),
        auth_url
    );
    let _ = webbrowser::open(&auth_url);
    tokio::time::timeout(Duration::from_secs(300), async {
        loop {
            let (mut socket, _) = listener.accept().await?;
            let mut bytes = Vec::new();
            let read = tokio::time::timeout(Duration::from_secs(5), async {
                loop {
                    let mut part = [0u8; 1024];
                    let n = socket.read(&mut part).await?;
                    if n == 0 { break; }
                    bytes.extend_from_slice(&part[..n]);
                    if bytes.windows(4).any(|w| w == b"\r\n\r\n") || bytes.len() > 8192 { break; }
                }
                Ok::<_, std::io::Error>(())
            }).await;
            if !matches!(read, Ok(Ok(()))) || bytes.len() > 8192 { continue; }
            let text = String::from_utf8_lossy(&bytes);
            let path = text.lines().next().unwrap_or_default().strip_prefix("GET ").and_then(|s| s.split_whitespace().next()).unwrap_or_default();
            let Some(query) = path.strip_prefix("/callback?") else {
                socket.write_all(b"HTTP/1.1 404 Not Found\r\nConnection: close\r\nContent-Length: 0\r\n\r\n").await?;
                continue;
            };
            let callback = format!("{origin}/callback?{query}");
            if state.handle_callback_url(&callback).await.is_err() {
                socket.write_all(b"HTTP/1.1 400 Bad Request\r\nConnection: close\r\n\r\nAuthorization failed. Return to the terminal.").await?;
                bail!("OAuth callback validation or token exchange failed (details withheld to protect credentials)");
            }
            socket.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nConnection: close\r\n\r\nSigned in. Return to mcp-tui.").await?;
            return Ok::<_, anyhow::Error>(());
        }
    }).await.context("Login timed out after five minutes")??;
    println!("Signed in. Credentials saved in the OS credential store.");
    Ok(())
}

pub async fn logout(resource: &str) -> Result<()> {
    OsStore::new(resource).clear().await?;
    Ok(())
}
