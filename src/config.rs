use crate::{
    profile::Profile,
    security::{Permissions, Policy},
};
use anyhow::Result;
use std::path::{Path, PathBuf};
pub fn directory() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config")
        })
        .join("mcp-tui")
}
#[derive(Clone)]
pub struct ProfileChoice {
    pub path: PathBuf,
    pub profile: std::result::Result<Profile, String>,
}
pub fn choices(dir: &Path) -> Result<Vec<ProfileChoice>> {
    if !dir.exists() {
        return Ok(vec![]);
    }
    let mut paths = std::fs::read_dir(dir)?
        .map(|e| e.map(|e| e.path()))
        .collect::<std::io::Result<Vec<_>>>()?;
    paths.sort();
    Ok(paths
        .into_iter()
        .filter(|p| p.is_file() && p.extension().is_some_and(|e| e == "toml"))
        .map(|path| {
            let profile = Profile::load(&path).map_err(|e| e.to_string());
            ProfileChoice { path, profile }
        })
        .collect())
}
/// A switched connection receives only its own persistent grants, never old CLI grants.
pub fn switch_policy(profile: &Profile, read_only: bool, permissions: &Permissions) -> Policy {
    Policy {
        read_only,
        allow_stdio: false,
        approved_reads: if profile.server.transport == "http" {
            permissions.reads_for(profile.server.url.as_deref().unwrap_or_default())
        } else {
            Default::default()
        },
    }
}
