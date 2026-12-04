use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::BTreeSet, path::Path};

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub profile: Metadata,
    pub server: Server,
    #[serde(default)]
    pub views: Vec<View>,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Metadata {
    pub name: String,
    pub version: u32,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Server {
    pub transport: String,
    pub url: Option<String>,
    pub command: Option<String>,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default = "no_auth")]
    pub auth: String,
    #[serde(default)]
    pub scopes: Vec<String>,
    pub client_id: Option<String>,
    #[serde(default = "timeout")]
    pub timeout_seconds: u64,
}
fn no_auth() -> String {
    "none".into()
}
fn timeout() -> u64 {
    30
}
impl Server {
    pub fn http(url: String) -> Self {
        Self {
            transport: "http".into(),
            url: Some(url),
            command: None,
            args: vec![],
            auth: no_auth(),
            scopes: vec![],
            client_id: None,
            timeout_seconds: timeout(),
        }
    }
    pub fn validate(&self) -> Result<()> {
        match self.transport.as_str() {
            "http" => {
                crate::security::validate_url(
                    self.url.as_deref().context("HTTP server needs url")?,
                )?;
                if self.command.is_some() || !self.args.is_empty() {
                    bail!("HTTP server cannot specify a command");
                }
            }
            "stdio" => {
                if self.command.as_deref().is_none_or(str::is_empty)
                    || self.url.is_some()
                    || self.auth != "none"
                {
                    bail!("Stdio needs a command and cannot use HTTP OAuth or URL");
                }
            }
            _ => bail!("transport must be http or stdio"),
        }
        if !matches!(self.auth.as_str(), "none" | "oauth")
            || !(1..=300).contains(&self.timeout_seconds)
        {
            bail!("Invalid auth or timeout");
        }
        Ok(())
    }
    pub fn destination(&self) -> String {
        if let Some(url) = &self.url {
            return url.clone();
        }
        format!(
            "{} {:?}",
            self.command.as_deref().unwrap_or_default(),
            self.args
        )
    }
}
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Renderer {
    #[default]
    Raw,
    Text,
    Markdown,
    List,
    Table,
    Detail,
    Json,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Column {
    pub title: String,
    pub pointer: String,
    #[serde(default)]
    pub format: FieldFormat,
}
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FieldFormat {
    #[default]
    Text,
    Markdown,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Section {
    pub title: String,
    pub pointer: String,
    #[serde(default)]
    pub format: FieldFormat,
    #[serde(default)]
    pub fields: Vec<Column>,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Search {
    pub argument: String,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Pagination {
    Offset {
        argument: String,
        limit_argument: String,
        page_size: u64,
    },
    Cursor {
        argument: String,
        next_cursor: String,
    },
    Limit {
        argument: String,
        step: u64,
        max: u64,
    },
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Binding {
    pub argument: String,
    pub pointer: String,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Action {
    pub title: String,
    pub key: String,
    pub view: String,
    #[serde(default)]
    pub bindings: Vec<Binding>,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct View {
    pub id: String,
    pub title: String,
    pub tool: String,
    #[serde(default)]
    pub renderer: Renderer,
    #[serde(default)]
    pub extract: String,
    pub decode_json: Option<String>,
    pub extract_fallback: Option<String>,
    #[serde(default)]
    pub columns: Vec<Column>,
    #[serde(default)]
    pub arguments: std::collections::BTreeMap<String, Value>,
    #[serde(default)]
    pub actions: Vec<Action>,
    pub default_action: Option<String>,
    pub search: Option<Search>,
    pub pagination: Option<Pagination>,
    #[serde(default)]
    pub sections: Vec<Section>,
    pub row_key: Option<String>,
    pub sort: Option<String>,
    pub key: Option<String>,
}
fn pointer(value: &str) -> Result<()> {
    if !value.is_empty() && !value.starts_with('/') {
        bail!("JSON Pointer must be empty or start with /");
    }
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        if c == '~' && !matches!(chars.next(), Some('0' | '1')) {
            bail!("Invalid JSON Pointer escape");
        }
    }
    Ok(())
}
impl Profile {
    pub fn load(path: &Path) -> Result<Self> {
        let bytes = std::fs::read(path)?;
        if bytes.len() > 256 * 1024 {
            bail!("Profile exceeds 256 KiB");
        }
        let p: Self = toml::from_str(std::str::from_utf8(&bytes)?)?;
        p.validate()?;
        Ok(p)
    }
    pub fn validate(&self) -> Result<()> {
        if self.profile.version != 1 {
            bail!("Unsupported profile schema version");
        }
        self.server.validate()?;
        let mut ids = BTreeSet::new();
        let mut keys = BTreeSet::new();
        for v in &self.views {
            if v.id.is_empty() || v.tool.is_empty() || !ids.insert(&v.id) {
                bail!("View IDs must be unique and tools nonempty");
            }
            pointer(&v.extract)?;
            if let Some(p) = &v.decode_json {
                pointer(p)?;
            }
            if let Some(p) = &v.extract_fallback {
                pointer(p)?;
            }
            if let Some(key) = &v.row_key {
                pointer(key)?;
            }
            if let Some(s) = &v.sort {
                pointer(s)?;
            }
            if let Some(key) = &v.key {
                check_key(key)?;
                if !keys.insert(key) {
                    bail!("Duplicate navigation key");
                }
            }
            if let Some(search) = &v.search
                && search.argument.is_empty()
            {
                bail!("Search needs an argument");
            }
            if let Some(pagination) = &v.pagination {
                let argument = match pagination {
                    Pagination::Offset {
                        argument,
                        limit_argument,
                        page_size,
                    } => {
                        if limit_argument.is_empty()
                            || limit_argument == argument
                            || *page_size == 0
                        {
                            bail!("Invalid offset pagination");
                        }
                        argument
                    }
                    Pagination::Cursor {
                        argument,
                        next_cursor,
                    } => {
                        pointer(next_cursor)?;
                        argument
                    }
                    Pagination::Limit {
                        argument,
                        step,
                        max,
                    } => {
                        if *step == 0 || *max < *step {
                            bail!("Invalid limit pagination");
                        }
                        argument
                    }
                };
                if argument.is_empty() || v.search.as_ref().is_some_and(|s| &s.argument == argument)
                {
                    bail!("Invalid pagination argument");
                }
            }
            for section in &v.sections {
                pointer(&section.pointer)?;
                for field in &section.fields {
                    pointer(&field.pointer)?;
                }
            }
            for c in &v.columns {
                pointer(&c.pointer)?;
            }
            if matches!(v.renderer, Renderer::Table) && v.columns.is_empty() {
                bail!("Tables need explicit columns");
            }
        }
        for v in &self.views {
            if let Some(key) = &v.default_action
                && !v.actions.iter().any(|a| &a.key == key)
            {
                bail!("Default action must reference an action key in the same view");
            }
            let mut action_keys = BTreeSet::new();
            for a in &v.actions {
                check_key(&a.key)?;
                if keys.contains(&a.key) || !action_keys.insert(&a.key) {
                    bail!("Conflicting action key");
                }
                if !ids.contains(&a.view) {
                    bail!("Action refers to unknown view");
                }
                for b in &a.bindings {
                    pointer(&b.pointer)?;
                    if b.argument.is_empty() {
                        bail!("Empty argument binding");
                    }
                }
            }
        }
        Ok(())
    }
    pub fn defaults(&self, view: &View) -> Value {
        json!(view.arguments)
    }
}
fn check_key(key: &str) -> Result<()> {
    if key.chars().count() != 1 || "qjkrweybR[]/?:\t\n ".contains(key) {
        bail!("Shortcut conflicts with built-in navigation");
    }
    Ok(())
}
pub fn bind(action: &Action, record: &Value, defaults: Value) -> Result<Value> {
    let mut args = defaults
        .as_object()
        .context("Arguments must be an object")?
        .clone();
    for b in &action.bindings {
        args.insert(
            b.argument.clone(),
            record
                .pointer(&b.pointer)
                .with_context(|| format!("Missing selected-record field {}", b.pointer))?
                .clone(),
        );
    }
    Ok(Value::Object(args))
}
