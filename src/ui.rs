use anyhow::{Context, Result};
use base64::Engine;
use crossterm::event::{Event, EventStream, KeyCode, KeyModifiers};
use futures::StreamExt;
use mcp_tui::{
    browse,
    client::{Catalog, Client},
    config,
    profile::{Profile, Renderer, View, bind},
    render,
    schema::{self, Field},
    security::{Permissions, Policy, clean},
};
use ratatui::{
    DefaultTerminal,
    layout::{Constraint, Layout},
    widgets::{Block, Borders, List, ListItem, ListState, Paragraph, Row, Table, TableState, Wrap},
};
use serde_json::{Value, json};
use std::io::{IsTerminal, Write};

#[derive(Clone)]
enum Kind {
    ToolsGroup,
    Tool(Value),
    Resource(String),
    Prompt(String),
    Template,
}
#[derive(Clone)]
struct Entry {
    title: String,
    description: String,
    schema: Value,
    kind: Kind,
    view: Option<View>,
}
#[derive(Clone)]
struct ResultPage {
    entry: Entry,
    value: Value,
    args: Value,
    row: usize,
    filter: String,
    scroll: u16,
    raw: bool,
}
enum Mode {
    Browse,
    Servers {
        choices: Vec<config::ProfileChoice>,
        selected: usize,
    },
    SwitchConfirm(Box<Profile>),
    Switching {
        next: Box<Profile>,
        policy: Policy,
    },
    Form,
    Edit,
    Choose {
        options: Vec<Value>,
        selected: usize,
    },
    Raw,
    Confirm(Value),
    Pending {
        args: Value,
        confirmed: bool,
    },
    Result,
    Search,
    Query,
    Filter,
    Export,
    Help,
}
struct FormFrame {
    fields: Vec<Field>,
    args: Value,
    selected: usize,
    item_schema: Option<Value>,
}
struct App {
    styles: crate::theme::Styles,
    entries: Vec<Entry>,
    selected: usize,
    tools_expanded: bool,
    rediscovered: bool,
    filter: String,
    mode: Mode,
    fields: Vec<Field>,
    form_stack: Vec<FormFrame>,
    item_schema: Option<Value>,
    form_args: Value,
    field: usize,
    buffer: String,
    active: Option<Entry>,
    result: Option<ResultPage>,
    history: Vec<ResultPage>,
    raw: bool,
    refreshing: bool,
    scroll: u16,
    status: String,
    destination: String,
    connection: String,
}
impl App {
    fn visible(&self) -> Vec<usize> {
        self.entries
            .iter()
            .enumerate()
            .filter(|(_, e)| {
                let generic_tool = matches!(e.kind, Kind::Tool(_)) && e.view.is_none();
                let matches_filter = e.title.to_lowercase().contains(&self.filter.to_lowercase());
                if matches!(e.kind, Kind::ToolsGroup) {
                    self.filter.is_empty()
                } else {
                    matches_filter
                        && (!generic_tool || self.tools_expanded || !self.filter.is_empty())
                }
            })
            .map(|(i, _)| i)
            .collect()
    }
    fn open(&mut self, mut entry: Entry, mut args: Value, policy: &Policy, edit: bool) {
        if matches!(entry.kind, Kind::ToolsGroup) {
            self.tools_expanded = !self.tools_expanded;
            return;
        }
        if let Kind::Tool(tool) = &entry.kind
            && self.rediscovered
        {
            let name = tool["name"].as_str();
            let fresh = self
                .entries
                .iter()
                .find(|e| matches!(&e.kind,Kind::Tool(t) if t["name"].as_str()==name));
            if let Some(fresh) = fresh {
                entry.kind = fresh.kind.clone();
                entry.schema = fresh.schema.clone();
            } else {
                self.status = "Tool is no longer available; choose another view".into();
                return;
            }
        }
        self.refreshing = false;
        if let Some(view) = &entry.view {
            args = browse::initial(view, args);
        }
        // Preserve bound/complex values; only fill omitted top-level schema defaults.
        if let Some(object) = args.as_object_mut()
            && let Some(properties) = entry.schema["properties"].as_object()
        {
            for (name, property) in properties {
                if let Some(default) = property.get("default") {
                    object
                        .entry(name.clone())
                        .or_insert_with(|| default.clone());
                }
            }
        }
        let direct = !edit
            && matches!(&entry.kind, Kind::Tool(tool)
            if policy.approved_reads.contains(tool["name"].as_str().unwrap_or_default()))
            && schema::validate(&entry.schema, &args).is_ok();
        self.form_stack.clear();
        self.item_schema = None;
        self.form_args = args.clone();
        self.fields = schema::fields(&entry.schema, &args);
        self.field = 0;
        self.buffer = serde_json::to_string_pretty(&args).unwrap_or_else(|_| "{}".into());
        self.active = Some(entry);
        self.mode = if direct {
            Mode::Pending {
                args,
                confirmed: false,
            }
        } else {
            Mode::Form
        };
        self.status.clear();
    }
    fn selected_entry(&self) -> Option<Entry> {
        self.visible()
            .get(self.selected)
            .map(|i| self.entries[*i].clone())
    }
    fn open_action(&mut self, key: Option<&str>, policy: &Policy) -> Result<()> {
        let Some(page) = &self.result else {
            return Ok(());
        };
        if page.value["isError"] == true {
            anyhow::bail!("Cannot navigate from an error response");
        }
        let Some(view) = &page.entry.view else {
            return Ok(());
        };
        let Some(key) = key.or(view.default_action.as_deref()) else {
            return Ok(());
        };
        let Some(action) = view.actions.iter().find(|a| a.key == key) else {
            return Ok(());
        };
        let record = if matches!(view.renderer, Renderer::List | Renderer::Table) {
            if !render::record_indices(&page.value, view, &page.filter)?.contains(&page.row) {
                anyhow::bail!("No selected visible record");
            }
            render::records(&page.value, view)?
                .get(page.row)
                .context("No selected record")?
                .clone()
        } else {
            render::extract(&page.value, view)?
        };
        let entry = self
            .entries
            .iter()
            .find(|e| e.view.as_ref().is_some_and(|v| v.id == action.view))
            .context("Target view unavailable")?
            .clone();
        let args = bind(
            action,
            &record,
            json!(entry.view.as_ref().unwrap().arguments),
        )?;
        self.open(entry, args, policy, false);
        Ok(())
    }
    fn back(&mut self) {
        if let Some(previous) = self.history.pop() {
            self.scroll = previous.scroll;
            self.raw = previous.raw;
            self.active = Some(previous.entry.clone());
            self.result = Some(previous);
            self.mode = Mode::Result;
            self.status.clear();
        } else {
            self.mode = Mode::Browse;
        }
    }
    fn refresh(&mut self, policy: &Policy) -> Result<()> {
        let page = self.result.as_ref().context("No result")?;
        let Kind::Tool(tool) = &page.entry.kind else {
            anyhow::bail!("Refresh is available for approved read tools");
        };
        if !policy
            .approved_reads
            .contains(tool["name"].as_str().unwrap_or_default())
        {
            anyhow::bail!("Refresh requires an approved read");
        }
        let entry = page.entry.clone();
        let args = page.args.clone();
        self.open(entry, args, policy, false);
        self.refreshing = matches!(self.mode, Mode::Pending { .. });
        Ok(())
    }
    fn more(&mut self, policy: &Policy) -> Result<()> {
        let page = self.result.as_ref().context("No result")?;
        let view = page.entry.view.as_ref().context("No pagination mapping")?;
        let args = browse::next(view, &page.args, &page.value)?;
        self.open(page.entry.clone(), args, policy, false);
        Ok(())
    }
    fn begin_query(&mut self) -> Result<()> {
        let page = self.result.as_ref().context("No result")?;
        let search = page
            .entry
            .view
            .as_ref()
            .and_then(|v| v.search.as_ref())
            .context("This view has no server search mapping; use F2 for arguments")?;
        self.buffer = page
            .args
            .get(&search.argument)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .into();
        self.mode = Mode::Query;
        Ok(())
    }
    fn submit_query(&mut self, policy: &Policy) -> Result<()> {
        let page = self.result.as_ref().context("No result")?;
        let args = browse::query(
            page.entry.view.as_ref().context("No view")?,
            &page.args,
            &self.buffer,
        )?;
        self.open(page.entry.clone(), args, policy, false);
        Ok(())
    }
    fn accept_result(&mut self, entry: Entry, args: Value, value: Value) -> Result<()> {
        if self.refreshing && value["isError"] == true {
            self.status = format!(
                "Refresh failed; previous result retained: {}",
                render::display(&value, None)
            );
            self.refreshing = false;
            self.mode = Mode::Result;
            return Ok(());
        }
        let mut row = 0;
        let mut filter = String::new();
        let mut scroll = 0;
        let mut raw = false;
        if let Some(mut old) = self.result.take() {
            old.scroll = self.scroll;
            old.raw = self.raw;
            if self.refreshing {
                row = old.row;
                filter = old.filter.clone();
                scroll = old.scroll;
                raw = old.raw;
                if let Some(view) = &entry.view
                    && let Ok(rows) = render::records(&value, view)
                {
                    row = row.min(rows.len().saturating_sub(1));
                    if let Some(key) = &view.row_key
                        && let Ok(previous) = render::records(&old.value, view)
                        && let Some(id) = previous.get(old.row).and_then(|r| r.pointer(key))
                    {
                        row = rows
                            .iter()
                            .position(|r| r.pointer(key) == Some(id))
                            .unwrap_or(row);
                    }
                }
            } else {
                self.history.push(old);
            }
        }
        self.refreshing = false;
        self.status = if value["isError"] == true {
            "Server reported a tool error".into()
        } else {
            "Completed".into()
        };
        self.result = Some(ResultPage {
            entry: entry.clone(),
            value,
            args: args.clone(),
            row,
            filter,
            scroll,
            raw,
        });
        if let Some(page) = &mut self.result
            && !page.filter.is_empty()
            && let Some(view) = &page.entry.view
            && let Ok(indices) = render::record_indices(&page.value, view, &page.filter)
            && !indices.contains(&page.row)
        {
            page.row = indices.first().copied().unwrap_or(0);
        }
        self.mode = Mode::Result;
        self.raw = raw;
        self.scroll = scroll;
        Ok(())
    }
    fn begin_filter(&mut self) -> Result<()> {
        let page = self.result.as_ref().context("No result")?;
        let view = page
            .entry
            .view
            .as_ref()
            .context("Local filtering needs a list/table profile")?;
        if !matches!(view.renderer, Renderer::List | Renderer::Table) {
            anyhow::bail!("Local filtering needs a list/table view");
        }
        self.buffer = page.filter.clone();
        self.mode = Mode::Filter;
        Ok(())
    }
    fn apply_filter(&mut self) -> Result<()> {
        let page = self.result.as_mut().context("No result")?;
        let view = page.entry.view.as_ref().context("No view")?;
        let indices = render::record_indices(&page.value, view, &self.buffer)?;
        page.filter = self.buffer.clone();
        if !indices.contains(&page.row) {
            page.row = indices.first().copied().unwrap_or(0);
        }
        self.scroll = 0;
        self.mode = Mode::Result;
        self.status = format!(
            "{} loaded rows match · Ctrl+F to change/clear",
            indices.len()
        );
        Ok(())
    }
    fn move_row(&mut self, down: bool) {
        if let Some(page) = &mut self.result
            && let Some(view) = &page.entry.view
            && let Ok(indices) = render::record_indices(&page.value, view, &page.filter)
        {
            let position = indices.iter().position(|i| *i == page.row).unwrap_or(0);
            let next = if down {
                (position + 1).min(indices.len().saturating_sub(1))
            } else {
                position.saturating_sub(1)
            };
            if let Some(row) = indices.get(next) {
                page.row = *row;
            }
        }
    }
    fn queue_switch(&mut self, next: Profile, read_only: bool, approve_stdio: bool) -> Result<()> {
        let permissions = Permissions::load(&config::directory().join("permissions.toml"))?;
        let mut policy = config::switch_policy(&next, read_only, &permissions);
        if next.server.transport == "stdio" && !approve_stdio {
            self.mode = Mode::SwitchConfirm(Box::new(next));
            return Ok(());
        }
        policy.allow_stdio = approve_stdio;
        self.mode = Mode::Switching {
            next: Box::new(next),
            policy,
        };
        Ok(())
    }
    fn install_profile(&mut self, catalog: &Catalog, profile: &Profile) {
        self.entries = build_entries(catalog, Some(profile));
        self.rediscovered = true;
        self.destination = profile.server.destination();
        self.selected = 0;
        self.tools_expanded = false;
        self.filter.clear();
        self.fields.clear();
        self.form_stack.clear();
        self.item_schema = None;
        self.form_args = json!({});
        self.field = 0;
        self.buffer.clear();
        self.active = None;
        self.result = None;
        self.history.clear();
        self.raw = false;
        self.scroll = 0;
        self.refreshing = false;
        self.mode = Mode::Browse;
        self.connection = "Ready".into();
        self.status = "Connected to selected profile; no tools executed".into();
    }
    fn enter_container(&mut self) -> Result<bool> {
        let Some(field) = self.fields.get(self.field) else {
            return Ok(false);
        };
        if schema::container_fields(&field.schema, None).is_none() {
            return Ok(false);
        }
        let Ok(value) = field.current() else {
            return Ok(false);
        };
        let Some((fields, args, item_schema)) =
            schema::container_fields(&field.schema, value.as_ref())
        else {
            return Ok(false);
        };
        anyhow::ensure!(
            self.form_stack.len() < 32,
            "Nesting limit reached; use raw JSON"
        );
        self.form_stack.push(FormFrame {
            fields: std::mem::replace(&mut self.fields, fields),
            args: std::mem::replace(&mut self.form_args, args),
            selected: self.field,
            item_schema: std::mem::replace(&mut self.item_schema, item_schema),
        });
        self.field = 0;
        Ok(true)
    }
    fn leave_container(&mut self, value: Option<Value>) -> Result<()> {
        if let Some(value) = &value {
            anyhow::ensure!(
                if self.item_schema.is_some() {
                    value.is_array()
                } else {
                    value.is_object()
                },
                "Container has the wrong JSON type"
            );
        }
        let frame = self.form_stack.pop().context("No parent form")?;
        self.fields = frame.fields;
        self.form_args = frame.args;
        self.field = frame.selected;
        self.item_schema = frame.item_schema;
        if let Some(value) = value {
            self.fields[self.field].set(value);
        }
        self.mode = Mode::Form;
        Ok(())
    }
    fn arguments(&self) -> Result<Value> {
        if self.item_schema.is_some() {
            return self
                .fields
                .iter()
                .map(|f| f.current()?.context("Array item needs a value"))
                .collect::<Result<Vec<_>>>()
                .map(Value::Array);
        }
        let mut args = self.form_args.clone();
        if let Some(object) = args.as_object_mut() {
            for field in &self.fields {
                object.remove(&field.name);
            }
            if let Some(values) = schema::arguments(&self.fields)?.as_object() {
                object.extend(values.clone());
            }
        }
        Ok(args)
    }
    fn prepare(&mut self, args: Value, policy: &Policy) -> Result<()> {
        if !self.form_stack.is_empty() {
            return self.leave_container(Some(args));
        }
        let entry = self.active.as_ref().context("No selection")?;
        schema::validate(&entry.schema, &args)?;
        self.form_stack.clear();
        self.item_schema = None;
        self.form_args = args.clone();
        self.fields = schema::fields(&entry.schema, &args);
        let approved = matches!(&entry.kind,Kind::Tool(tool)
            if policy.approved_reads.contains(tool["name"].as_str().unwrap_or_default()));
        if let Kind::Tool(tool) = &entry.kind
            && policy.read_only
        {
            policy.tool(tool["name"].as_str().unwrap_or_default(), false)?;
        }
        self.mode = if approved {
            Mode::Pending {
                args,
                confirmed: false,
            }
        } else {
            Mode::Confirm(args)
        };
        Ok(())
    }
}
struct Restore;
impl Drop for Restore {
    fn drop(&mut self) {
        ratatui::restore();
    }
}

fn build_entries(catalog: &Catalog, profile: Option<&Profile>) -> Vec<Entry> {
    let mut entries = Vec::new();
    if let Some(p) = &profile {
        for v in &p.views {
            if let Some(tool) = catalog.tools.iter().find(|t| t["name"] == v.tool) {
                entries.push(Entry {
                    title: v.title.clone(),
                    description: tool["description"].as_str().unwrap_or_default().into(),
                    schema: tool["inputSchema"].clone(),
                    kind: Kind::Tool(tool.clone()),
                    view: Some(v.clone()),
                });
            }
        }
    }
    if !catalog.tools.is_empty() {
        entries.push(Entry {
            title: format!("All tools ({})", catalog.tools.len()),
            description: "Enter to expand or collapse. Search also finds tools while collapsed."
                .into(),
            schema: Value::Null,
            kind: Kind::ToolsGroup,
            view: None,
        });
    }
    for tool in &catalog.tools {
        entries.push(Entry {
            title: format!("Tool · {}", tool["name"].as_str().unwrap_or("?")),
            description: tool["description"].as_str().unwrap_or_default().into(),
            schema: tool["inputSchema"].clone(),
            kind: Kind::Tool(tool.clone()),
            view: None,
        });
    }
    for resource in &catalog.resources {
        entries.push(Entry {
            title: format!("Resource · {}", resource["name"].as_str().unwrap_or("?")),
            description: resource["uri"].as_str().unwrap_or_default().into(),
            schema: json!({"type":"object","properties":{}}),
            kind: Kind::Resource(resource["uri"].as_str().unwrap_or_default().into()),
            view: None,
        });
    }
    for prompt in &catalog.prompts {
        let mut properties = serde_json::Map::new();
        let mut required = Vec::new();
        for arg in prompt["arguments"].as_array().into_iter().flatten() {
            if let Some(name) = arg["name"].as_str() {
                properties.insert(
                    name.into(),
                    json!({"type":"string","description":arg["description"]}),
                );
                if arg["required"] == true {
                    required.push(name);
                }
            }
        }
        entries.push(Entry {
            title: format!("Prompt · {}", prompt["name"].as_str().unwrap_or("?")),
            description: prompt["description"].as_str().unwrap_or_default().into(),
            schema: json!({"type":"object","properties":properties,"required":required}),
            kind: Kind::Prompt(prompt["name"].as_str().unwrap_or_default().into()),
            view: None,
        });
    }
    for t in &catalog.templates {
        entries.push(Entry{title:format!("Template · {}",t["name"].as_str().unwrap_or("?")),description:format!("{}\nEnter the expanded resource URI explicitly.",t["uriTemplate"].as_str().unwrap_or_default()),schema:json!({"type":"object","properties":{"uri":{"type":"string"}},"required":["uri"]}),kind:Kind::Template,view:None});
    }
    entries
}

pub async fn run(
    mut client: Client,
    catalog: Catalog,
    mut profile: Option<Profile>,
    mut policy: Policy,
    destination: String,
    theme: mcp_tui::settings::Theme,
) -> Result<()> {
    if !std::io::stdin().is_terminal() {
        anyhow::bail!(
            "The TUI requires an interactive terminal; use doctor for a connectivity check"
        );
    }
    let entries = build_entries(&catalog, profile.as_ref());
    let mut title = profile
        .as_ref()
        .map(|p| p.profile.name.as_str())
        .unwrap_or("Generic MCP")
        .to_owned();
    let mut app = App {
        styles: (&theme).into(),
        entries,
        selected: 0,
        tools_expanded: false,
        rediscovered: false,
        filter: String::new(),
        mode: Mode::Browse,
        fields: vec![],
        form_stack: vec![],
        item_schema: None,
        form_args: json!({}),
        field: 0,
        buffer: String::new(),
        active: None,
        result: None,
        history: vec![],
        raw: false,
        refreshing: false,
        scroll: 0,
        status: format!(
            "{} tools · {} resources · {} prompts. ? for help",
            catalog.tools.len(),
            catalog.resources.len(),
            catalog.prompts.len()
        ),
        destination,
        connection: "Ready".into(),
    };
    let mut terminal = ratatui::init();
    let guard = Restore;
    let mut events = EventStream::new();
    let result = event_loop(
        &mut terminal,
        &mut events,
        &mut app,
        &mut client,
        &mut policy,
        &mut title,
        &mut profile,
    )
    .await;
    drop(guard);
    client.close().await;
    result
}

async fn event_loop(
    terminal: &mut DefaultTerminal,
    events: &mut EventStream,
    app: &mut App,
    client: &mut Client,
    policy: &mut Policy,
    title: &mut String,
    profile: &mut Option<Profile>,
) -> Result<()> {
    loop {
        if let Mode::Switching {
            next,
            policy: next_policy,
        } = &app.mode
        {
            let next = next.clone();
            let next_policy = next_policy.clone();
            app.status = "Connecting to selected profile… Esc cancels".into();
            draw(terminal, app, title, policy.read_only)?;
            let started = std::time::Instant::now();
            let mut tick = tokio::time::interval(std::time::Duration::from_millis(250));
            let connect = client.switch(&next.server, &next_policy);
            tokio::pin!(connect);
            let response = loop {
                tokio::select! {
                    result=&mut connect=>break Some(result),
                    _=tick.tick()=>{
                        app.status=format!("Connecting {:.1}s · Esc cancels · No calls retried",started.elapsed().as_secs_f32());
                        draw(terminal,app,title,policy.read_only)?;
                    }
                    event=events.next()=>{
                        if matches!(event,Some(Ok(Event::Key(k))) if k.code==KeyCode::Esc || (k.code==KeyCode::Char('c') && k.modifiers.contains(KeyModifiers::CONTROL))) || event.is_none(){break None;}
                    }
                }
            };
            match response {
                Some(Ok(catalog)) => {
                    app.install_profile(&catalog, &next);
                    *title = next.profile.name.clone();
                    *policy = next_policy.clone();
                    *profile = Some((*next).clone());
                }
                Some(Err(error)) => {
                    app.mode = if app.result.is_some() {
                        Mode::Result
                    } else {
                        Mode::Browse
                    };
                    app.status = format!(
                        "Switch failed; previous connection retained: {}",
                        clean(&error.to_string())
                    );
                }
                None => {
                    app.mode = if app.result.is_some() {
                        Mode::Result
                    } else {
                        Mode::Browse
                    };
                    app.status = "Switch cancelled; previous connection retained".into();
                }
            }
        }

        if matches!(app.mode, Mode::Pending { .. })
            && let Err(error) = execute_pending(terminal, events, app, client, policy, title).await
        {
            app.mode = if app.refreshing {
                Mode::Result
            } else {
                Mode::Form
            };
            app.refreshing = false;
            app.status = format!(
                "Request failed: {} · F5 reconnect (no automatic retry)",
                clean(&error.to_string())
            );
        }
        if client.is_closed() {
            app.connection = "Disconnected · F5 reconnect".into();
        }
        draw(terminal, app, title, policy.read_only)?;
        let event = tokio::select! {
            event = events.next() => event,
            _ = tokio::time::sleep(std::time::Duration::from_millis(250)) => continue,
        };
        let Some(event) = event else {
            break;
        };
        let Event::Key(key) = event? else { continue };
        if key.kind != crossterm::event::KeyEventKind::Press {
            continue;
        }
        if key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL) {
            break;
        }
        if key.code == KeyCode::F(6) {
            if !app.form_stack.is_empty()
                || matches!(
                    app.mode,
                    Mode::Edit
                        | Mode::Choose { .. }
                        | Mode::Raw
                        | Mode::Export
                        | Mode::Query
                        | Mode::Filter
                )
            {
                app.status = "Finish or cancel editing before switching profiles".into();
                continue;
            }
            match config::choices(&config::directory().join("profiles")) {
                Ok(choices) => {
                    app.mode = Mode::Servers {
                        choices,
                        selected: 0,
                    }
                }
                Err(error) => {
                    app.status = format!("Cannot list profiles: {}", clean(&error.to_string()))
                }
            }
            continue;
        }
        if key.code == KeyCode::F(5) {
            if !app.form_stack.is_empty()
                || matches!(
                    app.mode,
                    Mode::Edit
                        | Mode::Choose { .. }
                        | Mode::Raw
                        | Mode::Export
                        | Mode::Query
                        | Mode::Filter
                )
            {
                app.status = "Finish or cancel editing before reconnecting".into();
                continue;
            }
            app.status = "Reconnecting… Esc cancels. No calls will be retried.".into();
            draw(terminal, app, title, policy.read_only)?;
            let started = std::time::Instant::now();
            let mut tick = tokio::time::interval(std::time::Duration::from_millis(250));
            let reconnect = client.reconnect(policy);
            tokio::pin!(reconnect);
            let response = loop {
                tokio::select! {
                    value=&mut reconnect=>break Some(value),
                    _=tick.tick()=>{
                        app.status=format!("Reconnecting {:.1}s · Esc cancels · No calls retried",started.elapsed().as_secs_f32());
                        draw(terminal,app,title,policy.read_only)?;
                    }
                    event=events.next()=>{
                        if matches!(event,Some(Ok(Event::Key(k))) if k.code==KeyCode::Esc || (k.code==KeyCode::Char('c') && k.modifiers.contains(KeyModifiers::CONTROL))) || event.is_none(){break None;}
                    }
                }
            };
            match response {
                Some(Ok(catalog)) => {
                    app.entries = build_entries(&catalog, profile.as_ref());
                    app.rediscovered = true;
                    app.selected = app.selected.min(app.visible().len().saturating_sub(1));
                    app.mode = if app.result.is_some() {
                        Mode::Result
                    } else {
                        Mode::Browse
                    };
                    app.connection = "Ready".into();
                    app.status = "Reconnected; capabilities refreshed. No calls retried.".into();
                }
                Some(Err(error)) => {
                    app.status = format!("Reconnect failed: {}", clean(&error.to_string()))
                }
                None => app.status = "Reconnect cancelled; previous connection retained".into(),
            }
            continue;
        }
        let outcome: Result<()> = async {
            match &app.mode {
                Mode::Switching { .. } => unreachable!("Switch dispatched before input"),
                Mode::SwitchConfirm(next) => match key.code {
                    KeyCode::Char('y') => {
                        app.queue_switch(*next.clone(), policy.read_only, true)?
                    }
                    KeyCode::Esc | KeyCode::Char('n') => {
                        app.mode = if app.result.is_some() {
                            Mode::Result
                        } else {
                            Mode::Browse
                        }
                    }
                    _ => {}
                },
                Mode::Servers { choices, selected } => match key.code {
                    KeyCode::Esc => {
                        app.mode = if app.result.is_some() {
                            Mode::Result
                        } else {
                            Mode::Browse
                        }
                    }
                    KeyCode::Down | KeyCode::Char('j') => {
                        app.mode = Mode::Servers {
                            choices: choices.clone(),
                            selected: (selected + 1).min(choices.len().saturating_sub(1)),
                        }
                    }
                    KeyCode::Up | KeyCode::Char('k') => {
                        app.mode = Mode::Servers {
                            choices: choices.clone(),
                            selected: selected.saturating_sub(1),
                        }
                    }
                    KeyCode::Enter => {
                        if let Some(choice) = choices.get(*selected) {
                            let next = choice
                                .profile
                                .clone()
                                .map_err(|e| anyhow::anyhow!("Invalid profile: {}", e))?;
                            app.queue_switch(next, policy.read_only, false)?;
                        }
                    }
                    _ => {}
                },
                Mode::Help => app.mode = Mode::Browse,
                Mode::Filter => match key.code {
                    KeyCode::Esc => app.mode = Mode::Result,
                    KeyCode::Enter => app.apply_filter()?,
                    KeyCode::Char('u') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                        app.buffer.clear()
                    }
                    KeyCode::Backspace => {
                        app.buffer.pop();
                    }
                    KeyCode::Char(c) => app.buffer.push(c),
                    _ => {}
                },
                Mode::Query => match key.code {
                    KeyCode::Esc => app.mode = Mode::Result,
                    KeyCode::Enter => app.submit_query(policy)?,
                    KeyCode::Char('u') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                        app.buffer.clear()
                    }
                    KeyCode::Backspace => {
                        app.buffer.pop();
                    }
                    KeyCode::Char(c) => app.buffer.push(c),
                    _ => {}
                },
                Mode::Search => match key.code {
                    KeyCode::Esc => {
                        app.filter.clear();
                        app.mode = Mode::Browse;
                    }
                    KeyCode::Enter => app.mode = Mode::Browse,
                    KeyCode::Backspace => {
                        app.filter.pop();
                        app.selected = 0;
                    }
                    KeyCode::Char(c) => {
                        app.filter.push(c);
                        app.selected = 0;
                    }
                    _ => {}
                },
                Mode::Choose { options, selected } => {
                    let mut selected = *selected;
                    match key.code {
                        KeyCode::Esc => app.mode = Mode::Form,
                        KeyCode::Enter => {
                            app.fields[app.field].set(options[selected].clone());
                            app.mode = Mode::Form;
                        }
                        KeyCode::Down | KeyCode::Char('j') => {
                            selected = (selected + 1) % options.len();
                            app.mode = Mode::Choose {
                                options: options.clone(),
                                selected,
                            };
                        }
                        KeyCode::Up | KeyCode::Char('k') => {
                            selected = (selected + options.len() - 1) % options.len();
                            app.mode = Mode::Choose {
                                options: options.clone(),
                                selected,
                            };
                        }
                        _ => {}
                    }
                }
                Mode::Edit | Mode::Raw | Mode::Export => match key.code {
                    KeyCode::Esc => {
                        app.mode = if matches!(app.mode, Mode::Export) {
                            Mode::Result
                        } else {
                            Mode::Form
                        }
                    }
                    KeyCode::Char('u') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                        app.buffer.clear()
                    }
                    KeyCode::Enter if key.modifiers.contains(KeyModifiers::ALT) => {
                        app.buffer.push('\n')
                    }
                    KeyCode::Enter => {
                        if matches!(app.mode, Mode::Edit) {
                            app.fields[app.field].value = app.buffer.clone();
                            app.fields[app.field].present = true;
                            app.mode = Mode::Form;
                        } else if matches!(app.mode, Mode::Raw) {
                            let args = serde_json::from_str(&app.buffer).context("Invalid JSON")?;
                            app.prepare(args, policy)?;
                        } else {
                            let value = &app.result.as_ref().context("No result")?.value;
                            let mut options = std::fs::OpenOptions::new();
                            options.write(true).create_new(true);
                            #[cfg(unix)]
                            {
                                use std::os::unix::fs::OpenOptionsExt;
                                options.mode(0o600);
                            }
                            let mut file = options
                                .open(&app.buffer)
                                .context("Export failed (existing files are never overwritten)")?;
                            file.write_all(serde_json::to_string_pretty(value)?.as_bytes())?;
                            app.status =
                                "Saved private JSON file. It may contain sensitive data.".into();
                            app.mode = Mode::Result;
                        }
                    }
                    KeyCode::Backspace => {
                        app.buffer.pop();
                    }
                    KeyCode::Char(c) => app.buffer.push(c),
                    _ => {}
                },
                Mode::Pending { .. } => unreachable!("Pending calls are dispatched before input"),
                Mode::Confirm(args) => {
                    if key.code == KeyCode::Char('y') {
                        app.mode = Mode::Pending {
                            args: args.clone(),
                            confirmed: true,
                        };
                    } else if matches!(key.code, KeyCode::Esc | KeyCode::Char('n')) {
                        app.mode = Mode::Form;
                    }
                }
                Mode::Form => match key.code {
                    KeyCode::Esc => {
                        if app.form_stack.is_empty() {
                            app.mode = Mode::Browse;
                        } else {
                            app.leave_container(None)?;
                        }
                    }
                    KeyCode::Down | KeyCode::Char('j') => {
                        app.field = (app.field + 1).min(app.fields.len().saturating_sub(1))
                    }
                    KeyCode::Up | KeyCode::Char('k') => app.field = app.field.saturating_sub(1),
                    KeyCode::Enter => {
                        if app.enter_container()? {
                            return Ok(());
                        }
                        if let Some(field) = app.fields.get_mut(app.field) {
                            if let Some(options) = field.choices() {
                                let current = field.current().ok().flatten();
                                let selected = options
                                    .iter()
                                    .position(|v| Some(v) == current.as_ref())
                                    .unwrap_or(0);
                                app.mode = Mode::Choose { options, selected };
                            } else if !field.toggle() {
                                app.buffer = field.value.clone();
                                app.mode = Mode::Edit;
                            }
                        } else {
                            app.prepare(app.arguments()?, policy)?;
                        }
                    }
                    KeyCode::Char(' ') => {
                        if let Some(field) = app.fields.get_mut(app.field) {
                            field.toggle();
                        }
                    }
                    KeyCode::Char('a') if app.item_schema.is_some() => {
                        app.fields.push(schema::array_field(
                            app.fields.len(),
                            app.item_schema.as_ref().unwrap(),
                        ));
                        app.field = app.fields.len() - 1;
                    }
                    KeyCode::Delete if app.item_schema.is_some() => {
                        if app.field < app.fields.len() {
                            app.fields.remove(app.field);
                        }
                        for (i, field) in app.fields.iter_mut().enumerate() {
                            field.name = i.to_string();
                        }
                        app.field = app.field.min(app.fields.len().saturating_sub(1));
                    }
                    KeyCode::Delete => {
                        if let Some(field) = app.fields.get_mut(app.field) {
                            field.unset();
                        }
                    }
                    KeyCode::Char('r') => {
                        app.buffer = serde_json::to_string_pretty(
                            &app.arguments().unwrap_or_else(|_| app.form_args.clone()),
                        )?;
                        app.mode = Mode::Raw;
                    }
                    KeyCode::Char('x') => {
                        app.prepare(app.arguments()?, policy)?;
                    }
                    _ => {}
                },
                Mode::Result => match key.code {
                    KeyCode::Char('f') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                        app.begin_filter()?
                    }
                    KeyCode::Char('R') => app.refresh(policy)?,
                    KeyCode::Char('/') => app.begin_query()?,
                    KeyCode::Char(']') => app.more(policy)?,
                    KeyCode::Char('[') => {
                        let current = app.result.as_ref().and_then(|p| p.entry.view.as_ref());
                        let previous = app.history.last().and_then(|p| p.entry.view.as_ref());
                        if current
                            .zip(previous)
                            .is_some_and(|(a, b)| a.pagination.is_some() && a.id == b.id)
                        {
                            app.back();
                        } else {
                            app.status = "No previous page in history".into();
                        }
                    }
                    KeyCode::F(2) => {
                        if let Some(page) = &app.result {
                            app.open(page.entry.clone(), page.args.clone(), policy, true);
                        }
                    }
                    KeyCode::Esc => app.mode = Mode::Browse,
                    KeyCode::Char('b') | KeyCode::Backspace => app.back(),
                    KeyCode::Char('r') => {
                        app.raw = !app.raw;
                        app.scroll = 0;
                    }
                    KeyCode::Char('y') => {
                        let value = &app.result.as_ref().context("No result")?.value;
                        let text = render::raw(value);
                        if text.len() > 100_000 {
                            anyhow::bail!("Result too large for terminal clipboard; use export");
                        }
                        let encoded =
                            base64::engine::general_purpose::STANDARD.encode(text.as_bytes());
                        print!("\x1b]52;c;{encoded}\x07");
                        std::io::stdout().flush()?;
                        app.status =
                            "Clipboard request sent; terminal support varies. e exports instead."
                                .into();
                    }
                    KeyCode::Char('e') => {
                        app.buffer = "mcp-result.json".into();
                        app.mode = Mode::Export;
                    }
                    KeyCode::Down | KeyCode::Char('j') => {
                        app.scroll = app.scroll.saturating_add(1);
                        app.move_row(true);
                    }
                    KeyCode::Up | KeyCode::Char('k') => {
                        app.scroll = app.scroll.saturating_sub(1);
                        app.move_row(false);
                    }
                    KeyCode::Enter => app.open_action(None, policy)?,
                    KeyCode::Char(c) => app.open_action(Some(&c.to_string()), policy)?,
                    _ => {}
                },
                Mode::Browse => match key.code {
                    KeyCode::F(2) => {
                        if let Some(entry) = app.selected_entry() {
                            let args = entry
                                .view
                                .as_ref()
                                .map(|v| json!(v.arguments))
                                .unwrap_or(json!({}));
                            app.open(entry, args, policy, true);
                        }
                    }
                    KeyCode::Down | KeyCode::Char('j') => {
                        app.selected = (app.selected + 1).min(app.visible().len().saturating_sub(1))
                    }
                    KeyCode::Up | KeyCode::Char('k') => {
                        app.selected = app.selected.saturating_sub(1)
                    }
                    KeyCode::Char('/') => app.mode = Mode::Search,
                    KeyCode::Char('?') => app.mode = Mode::Help,
                    KeyCode::Enter => {
                        if let Some(entry) = app.selected_entry() {
                            let args = entry
                                .view
                                .as_ref()
                                .map(|v| json!(v.arguments))
                                .unwrap_or(json!({}));
                            app.open(entry, args, policy, false);
                        }
                    }
                    KeyCode::Char(c) => {
                        if let Some(entry) = app
                            .entries
                            .iter()
                            .find(|e| {
                                e.view
                                    .as_ref()
                                    .is_some_and(|v| v.key.as_deref() == Some(&c.to_string()))
                            })
                            .cloned()
                        {
                            let args = json!(entry.view.as_ref().unwrap().arguments);
                            app.open(entry, args, policy, false);
                        }
                    }
                    _ => {}
                },
            }
            Ok(())
        }
        .await;
        if let Err(e) = outcome {
            app.status = clean(&e.to_string());
        }
        if key.code == KeyCode::Char('q')
            && matches!(app.mode, Mode::Browse | Mode::Result | Mode::Help)
        {
            break;
        }
    }
    Ok(())
}

async fn execute_pending(
    terminal: &mut DefaultTerminal,
    events: &mut EventStream,
    app: &mut App,
    client: &Client,
    policy: &Policy,
    title: &str,
) -> Result<()> {
    let Mode::Pending { args, confirmed } = &app.mode else {
        return Ok(());
    };
    let args = args.clone();
    let confirmed = *confirmed;
    let entry = app.active.clone().context("No active entry")?;
    if let Kind::Tool(tool) = &entry.kind {
        policy.tool(tool["name"].as_str().unwrap_or_default(), confirmed)?;
    }
    app.connection = "Waiting".into();
    let started = std::time::Instant::now();
    let mut tick = tokio::time::interval(std::time::Duration::from_millis(250));
    let (feedback, mut progress) = tokio::sync::watch::channel(None);
    let mut latest_progress = String::new();
    app.status = "Loading… Esc cancels (remote effects may already have occurred)".into();
    draw(terminal, app, title, policy.read_only)?;
    let call = async {
        match &entry.kind {
            Kind::ToolsGroup => anyhow::bail!("Select a tool first"),
            Kind::Tool(tool) => {
                client
                    .call_with_progress(
                        tool,
                        args.clone(),
                        policy,
                        confirmed,
                        Some(feedback.clone()),
                    )
                    .await
            }
            Kind::Resource(uri) => client.read(uri).await,
            Kind::Prompt(name) => client.prompt(name, args.clone()).await,
            Kind::Template => {
                client
                    .read(args["uri"].as_str().context("Missing URI")?)
                    .await
            }
        }
    };
    tokio::pin!(call);
    let response = loop {
        tokio::select! {
            value=&mut call=>break Some(value),
            _=progress.changed()=>{
                if let Some(update)=progress.borrow_and_update().clone() {
                    latest_progress = format!("Server progress: {}{} {}", update.progress,
                        update.total.map(|t|format!("/{t}")).unwrap_or_default(), update.message.unwrap_or_default());
                }
            }
            _=tick.tick()=>{
                app.status=format!("Waiting {:.1}s · {} · Esc cancels",started.elapsed().as_secs_f32(),latest_progress);
                draw(terminal,app,title,policy.read_only)?;
            }
            event=events.next()=>{
                if let Some(Ok(Event::Key(k)))=event {
                    if k.code==KeyCode::Esc || (k.code==KeyCode::Char('c') && k.modifiers.contains(KeyModifiers::CONTROL)){break None;}
                } else if event.is_none(){break None;}
            }
        }
    };
    app.connection = if client.is_closed() {
        "Disconnected · F5 reconnect"
    } else if matches!(response, Some(Err(_))) {
        "Request failed"
    } else {
        "Ready"
    }
    .into();
    match response {
        Some(Ok(value)) => app.accept_result(entry.clone(), args.clone(), value)?,
        Some(Err(e)) => {
            return Err(e);
        }
        None => {
            app.status = "Cancelled locally; verify remote state before retrying a write.".into();
            app.mode = if app.refreshing {
                Mode::Result
            } else {
                Mode::Form
            };
            app.refreshing = false;
        }
    }
    Ok(())
}

fn draw<B: ratatui::backend::Backend>(
    terminal: &mut ratatui::Terminal<B>,
    app: &App,
    title: &str,
    read_only: bool,
) -> Result<()>
where
    B::Error: Send + Sync + 'static,
{
    terminal.draw(|frame| {
        let area=frame.area();
        frame.render_widget(Block::default().style(app.styles.base),area);
        if area.width < 48 || area.height < 12 {
            frame.render_widget(Paragraph::new("mcp-tui: enlarge terminal to at least 48 × 12. Ctrl+C exits."),area);
            return;
        }
        let regions=Layout::vertical([Constraint::Length(3),Constraint::Min(3),Constraint::Length(3)]).split(area);
        frame.render_widget(Paragraph::new(clean(&format!("mcp-tui · {title} · {} · {} · F5 Reconnect · F6 Profiles\n{}",app.connection,if read_only{"READ ONLY"}else{"Approved reads run directly"},app.destination))).style(app.styles.accent).block(app.styles.block(Borders::BOTTOM)),regions[0]);
        let panes=Layout::horizontal([Constraint::Percentage(if area.width<80 {0}else{28}),Constraint::Min(1)]).split(regions[1]);
        let visible=app.visible();
        let items:Vec<_>=visible.iter().map(|i|{
            let entry=&app.entries[*i];
            let label=if matches!(entry.kind,Kind::ToolsGroup){
                format!("{} {}",if app.tools_expanded{"▾"}else{"▸"},entry.title)
            } else if matches!(entry.kind,Kind::Tool(_)) && entry.view.is_none(){
                format!("  {}",entry.title)
            } else {entry.title.clone()};
            ListItem::new(clean(&label))
        }).collect();
        let mut state=ListState::default().with_selected(Some(app.selected));
        frame.render_stateful_widget(List::new(items).block(app.styles.block(Borders::ALL).title("Navigation")).highlight_style(app.styles.selection),panes[0],&mut state);
        let (heading,body)=match &app.mode {
            Mode::Servers{choices,selected}=>("Profiles · j/k move · Enter connect · Esc cancel".into(),
                if choices.is_empty(){format!("No profiles found in {}",config::directory().join("profiles").display())}else{
                    choices.iter().enumerate().map(|(i,c)|format!("{} {}\n  {}",if i==*selected{"›"}else{" "},
                        c.profile.as_ref().map(|p|format!("{} · {}",p.profile.name,p.server.destination())).unwrap_or_else(|_|"INVALID PROFILE".into()),c.path.display())).collect::<Vec<_>>().join("\n\n")}),
            Mode::SwitchConfirm(next)=>("Approve local server launch?".into(),format!("{}\n{}\n\ny Launch and connect · n Cancel\nRead permissions from the previous connection will not transfer.",next.profile.name,next.server.destination())),
            Mode::Switching{next,..}=>("Connecting".into(),format!("{}\n{}\nEsc cancels",next.profile.name,next.server.destination())),
            Mode::Browse|Mode::Search=>{
                let body=app.selected_entry().map(|e|if matches!(e.kind,Kind::ToolsGroup) || e.view.is_some(){format!("{}\n\n{}",e.title,e.description)}else{format!("{}\n\n{}\n\nInput schema\n{}",e.title,e.description,render::raw(&e.schema))}).unwrap_or_else(||"No matching capabilities".into());
                (format!("Browse / {}",app.filter),body)
            },
            Mode::Filter => ("Filter loaded rows · Enter apply · Ctrl+U clear · Esc cancel".into(),app.buffer.clone()),
            Mode::Query => ("Search server · Enter submit · Ctrl+U clear · Esc cancel".into(),app.buffer.clone()),
            Mode::Help=>("Help".into(),"j/k or arrows: navigate\nEnter: open tool/form field or toggle All tools\nF2: edit arguments before opening a view\nF5: reconnect and rediscover; no calls are retried\nF6: switch configured profiles; permissions stay destination-scoped\n/: filter navigation\nForm: Enter edit/choose/toggle, Space boolean, Delete unset, x submit, r raw JSON\nNested: x saves to parent, Esc discards; arrays: a adds, Delete removes\nEditor: Enter saves, Alt+Enter inserts newline\nConfirmation: y execute, n cancel\nResult: Ctrl+F filters loaded rows; j/k scroll/select, / server search, R refresh, ] more, [ previous page\nr raw, y copy, e export, b/Backspace back\nEnter: run the profile-defined default action\nProfile action keys appear below results\nEsc: back/cancel; Ctrl+C: quit\nq: quit outside editors\n\nUser-approved reads run directly on navigation. Other calls require confirmation. Tool annotations are advisory.\nProfiles cannot launch processes without approval or authorize calls.\nPrompts are retrieved as content, never sent to an LLM.".into()),
            Mode::Form=>{
                let mut text=app.active.as_ref().map(|e|format!("{}\n{}\n\n",e.title,e.description)).unwrap_or_default();
                for (i,f) in app.fields.iter().enumerate(){
                    let secret=is_secret(&f.name,&f.schema);
                    text.push_str(&format!("{} {}{} [{}] = {}\n",if i==app.field{"›"}else{" "},f.name,if f.required && !f.present{" [required: missing]"}else if f.required{" [required]"}else{" [optional]"},f.schema["type"],if !f.present{"[unset]"}else if secret&&!f.value.is_empty(){"[hidden]"}else if matches!(f.schema["type"].as_str(),Some("object"|"array")){"[structured value · Enter to edit]"}else if f.value.is_empty(){"\"\""}else{&f.value}));
                }
                text.push_str("\nEnter edit/select/toggle · Space boolean · Delete unset · x submit · r raw JSON · Esc back\nNon-string fields use JSON, e.g. true, 42, null, [], {}.\nUnset optional fields are omitted. Empty strings and null remain explicit values.\n");
                if let Some(f)=app.fields.get(app.field){text.push_str(&render::raw(&f.schema));}
                if app.item_schema.is_some() { text.push_str("\nArray: a adds an item · Delete removes selected item\n"); }
                if !app.form_stack.is_empty() { text.push_str("\nNested form: x saves to parent · Esc discards changes\n"); }
                let path=app.form_stack.iter().map(|f|f.fields[f.selected].name.as_str()).collect::<Vec<_>>().join(" / ");
                (if path.is_empty(){"Arguments".into()}else{format!("Arguments / {path}")},text)
            },
            Mode::Choose {options,selected} => ("Choose value · j/k move · Enter select · Esc cancel".into(),
                options.iter().enumerate().map(|(i,value)|format!("{} {}",if i==*selected{"›"}else{" "},render::cell(Some(value)))).collect::<Vec<_>>().join("\n")),
            Mode::Edit|Mode::Raw|Mode::Export=>{
                let hidden=matches!(app.mode,Mode::Edit)&&app.fields.get(app.field).is_some_and(|f|is_secret(&f.name,&f.schema));
                (if matches!(app.mode,Mode::Export){"Export path (no overwrite)"}else{"Edit · Enter save · Alt+Enter newline · Esc cancel"}.into(),if hidden{"•".repeat(app.buffer.chars().count())}else{app.buffer.clone()})
            },
            Mode::Pending { .. } => ("Loading".into(),format!("{}\n\n{}",app.active.as_ref().map(|e|e.title.as_str()).unwrap_or("Request"),app.status)),
            Mode::Confirm(args)=>{
                let name=app.active.as_ref().map(|e|e.title.as_str()).unwrap_or_default();
                ("Approve this operation?".into(),format!("{name}\nDestination: {}\nArgument fields: {}\n\nThis operation may change remote state.\nServer annotations do not establish safety.\n\ny Execute once · n Cancel\n\nValues are hidden here; review them in the form.",app.destination,args.as_object().map(|o|o.keys().cloned().collect::<Vec<_>>().join(", ")).unwrap_or_default()))
            },
            Mode::Result=>{
                if let Some(page)=&app.result {
                    let mut text=if app.raw{render::raw(&page.value)}else{render::display(&page.value,page.entry.view.as_ref())};
                    if let Some(view)=&page.entry.view
                        && !view.actions.is_empty(){text.push_str(&format!("\n\nSelected record: {}\n",page.row+1));for a in &view.actions{text.push_str(&format!("{} {}\n",a.key,a.title));}}
                    let crumbs=app.history.iter().map(|h|h.entry.title.as_str()).chain(std::iter::once(page.entry.title.as_str())).collect::<Vec<_>>().join(" › ");
                    (if page.filter.is_empty(){crumbs}else{format!("{crumbs} · Filter: {}",page.filter)},text)
                } else {("Result".into(),String::new())}
            }
        };
        let scroll=if matches!(app.mode,Mode::Result){app.scroll}else{0};
        let mut tabular=false;
        if matches!(app.mode,Mode::Result) && !app.raw
            && let Some(page)=&app.result
            && page.value["isError"] != true
            && let Some(view)=&page.entry.view
            && matches!(view.renderer,Renderer::List|Renderer::Table)
            && let Ok(records)=render::records(&page.value,view) {
                let widths=vec![Constraint::Ratio(1,view.columns.len().max(1) as u32);view.columns.len().max(1)];
                let visible=render::record_indices(&page.value,view,&page.filter).unwrap_or_default();
                let rows=visible.iter().map(|i|&records[*i]).map(|record| Row::new(if view.columns.is_empty(){vec![render::cell(Some(record))]}else{view.columns.iter().map(|c|render::cell(record.pointer(&c.pointer))).collect()}));
                let header=Row::new(view.columns.iter().map(|c|clean(&c.title))).style(app.styles.accent);
                let mut selection=TableState::default().with_selected(visible.iter().position(|i|*i==page.row));
                frame.render_stateful_widget(Table::new(rows,widths).header(header).row_highlight_style(app.styles.selection).highlight_symbol("› ").block(app.styles.block(Borders::ALL).title(clean(&heading))),panes[1],&mut selection);
                tabular=true;
        }
        if !tabular { frame.render_widget(Paragraph::new(clean(&body)).wrap(Wrap{trim:false}).scroll((scroll,0)).block(app.styles.block(Borders::ALL).title(clean(&heading))),panes[1]); }
        let hints=if matches!(app.mode,Mode::Result) {
            let actions=app.result.as_ref().and_then(|p|p.entry.view.as_ref()).map(|v|v.actions.iter().map(|a|format!("{} {}",if v.default_action.as_deref()==Some(&a.key){format!("Enter/{}",a.key)}else{a.key.clone()},a.title)).collect::<Vec<_>>().join(" · ")).unwrap_or_default();
            format!("{actions} · Ctrl+F Filter · / Search · R Refresh · ] More · [ Prev · F2 Args · b Back")
        } else { "j/k Move · Enter Open · F2 Arguments · / Search · ? Help · Esc Back · q Quit".into() };
        frame.render_widget(Paragraph::new(clean(&format!("{}\n{}",app.status,hints))).wrap(Wrap{trim:false}).style(app.styles.status).block(app.styles.block(Borders::TOP)),regions[2]);
    })?;
    Ok(())
}
fn is_secret(name: &str, schema: &Value) -> bool {
    schema["writeOnly"] == true
        || schema["format"] == "password"
        || ["password", "token", "secret", "api_key"]
            .iter()
            .any(|s| name.to_lowercase().contains(s))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn app() -> App {
        App {
            styles: (&mcp_tui::settings::Theme::default()).into(),
            entries: vec![],
            selected: 0,
            tools_expanded: false,
            rediscovered: false,
            filter: String::new(),
            mode: Mode::Browse,
            fields: vec![],
            form_stack: vec![],
            item_schema: None,
            form_args: json!({}),
            field: 0,
            buffer: String::new(),
            active: None,
            result: None,
            history: vec![],
            raw: false,
            refreshing: false,
            scroll: 0,
            status: String::new(),
            destination: String::new(),
            connection: "Ready".into(),
        }
    }
    fn entry(schema: Value) -> Entry {
        Entry {
            title: "Browse".into(),
            description: String::new(),
            schema: schema.clone(),
            kind: Kind::Tool(
                json!({"name":"browse","inputSchema":schema,"annotations":{"readOnlyHint":true}}),
            ),
            view: None,
        }
    }
    #[test]
    fn explicit_read_grant_and_valid_arguments_are_required_for_direct_navigation() {
        let mut app = app();
        let schema = json!({"type":"object","required":["id"],"properties":{"id":{"type":"string","minLength":1},"limit":{"type":"integer","default":10}}});
        let mut policy = Policy::default();
        app.open(entry(schema.clone()), json!({"id":"abc"}), &policy, false);
        assert!(matches!(app.mode, Mode::Form)); // Annotation alone cannot approve.
        app.prepare(json!({"id":"abc"}), &policy).unwrap();
        assert!(matches!(app.mode, Mode::Confirm(_)));
        policy.approved_reads.insert("browse".into());
        app.open(entry(schema.clone()), json!({}), &policy, false);
        assert!(matches!(app.mode, Mode::Form)); // Missing string is not invented as "".
        app.open(entry(schema.clone()), json!({"id":"abc"}), &policy, false);
        assert!(
            matches!(&app.mode,Mode::Pending{args,confirmed:false} if args==&json!({"id":"abc","limit":10}))
        );
        app.open(entry(schema), json!({"id":"abc"}), &policy, true);
        assert!(matches!(app.mode, Mode::Form)); // F2 never runs a tool.
        app.prepare(json!({"id":"abc"}), &policy).unwrap();
        assert!(matches!(
            app.mode,
            Mode::Pending {
                confirmed: false,
                ..
            }
        ));
        policy.approved_reads.clear();
        policy.read_only = true;
        assert!(app.prepare(json!({"id":"abc"}), &policy).is_err());
    }
    #[test]
    fn direct_navigation_preserves_complex_bound_arguments() {
        let mut app = app();
        let policy = Policy {
            approved_reads: ["browse".into()].into_iter().collect(),
            ..Default::default()
        };
        let args = json!({"nested":{"array":[1,null,true]},"extra":"preserved"});
        app.open(
            entry(json!({"type":"object"})),
            args.clone(),
            &policy,
            false,
        );
        assert!(matches!(&app.mode,Mode::Pending{args:actual,..} if actual==&args));
    }
    #[test]
    fn default_action_uses_selected_record_and_retains_permission_checks() {
        let profile = Profile::load(std::path::Path::new("profiles/mock-library.toml")).unwrap();
        let mut app = app();
        app.entries = profile
            .views
            .iter()
            .map(|view| Entry {
                title: view.title.clone(),
                description: String::new(),
                schema: json!({"type":"object"}),
                kind: Kind::Tool(json!({"name":view.tool})),
                view: Some(view.clone()),
            })
            .collect();
        let page = ResultPage {
            entry: app.entries[0].clone(),
            value: json!({"structuredContent":{"items":[{"key":"systems"},{"key":"fiction"}]}}),
            args: json!({}),
            row: 1,
            filter: String::new(),
            scroll: 7,
            raw: true,
        };
        app.result = Some(page.clone());
        app.mode = Mode::Result;
        let policy = Policy {
            approved_reads: ["books".into()].into_iter().collect(),
            ..Default::default()
        };
        app.open_action(None, &policy).unwrap();
        assert!(
            matches!(&app.mode,Mode::Pending{args,confirmed:false} if args==&json!({"shelf":"fiction","offset":0,"limit":2}))
        );
        app.mode = Mode::Result;
        app.result
            .as_mut()
            .unwrap()
            .entry
            .view
            .as_mut()
            .unwrap()
            .default_action = None;
        app.open_action(None, &policy).unwrap();
        assert!(matches!(app.mode, Mode::Result)); // No guessed first action.
        app.result = Some(page.clone());
        app.open_action(None, &Policy::default()).unwrap();
        assert!(matches!(app.mode, Mode::Form)); // Default action grants no permission.
        app.history.push(page);
        app.scroll = 0;
        app.raw = false;
        app.back();
        assert_eq!(app.result.as_ref().unwrap().row, 1);
        assert_eq!(app.scroll, 7);
        assert!(app.raw);
    }
    #[test]
    fn refresh_keeps_identity_and_history_and_retains_data_on_error() {
        let p = Profile::load(std::path::Path::new("profiles/mock-library.toml")).unwrap();
        let mut app = app();
        let mut e = entry(json!({"type":"object"}));
        e.view = Some(p.views[1].clone());
        let policy = Policy {
            approved_reads: ["browse".into()].into_iter().collect(),
            ..Default::default()
        };
        app.result = Some(ResultPage {
            entry: e.clone(),
            args: json!({"shelf":"systems","offset":0,"limit":2}),
            value: json!({"structuredContent":{"items":[{"book_key":"a"},{"book_key":"b"}]}}),
            row: 1,
            filter: String::new(),
            scroll: 0,
            raw: false,
        });
        app.scroll = 5;
        app.raw = true;
        assert!(app.refresh(&Policy::default()).is_err());
        app.refresh(&policy).unwrap();
        assert!(app.refreshing);
        let args = app.form_args.clone();
        app.accept_result(
            e.clone(),
            args.clone(),
            json!({"structuredContent":{"items":[{"book_key":"b"},{"book_key":"a"}]}}),
        )
        .unwrap();
        assert_eq!(app.result.as_ref().unwrap().row, 0);
        assert_eq!(app.scroll, 5);
        assert!(app.raw);
        assert!(app.history.is_empty());
        let before = app.result.as_ref().unwrap().value.clone();
        app.refresh(&policy).unwrap();
        app.accept_result(
            e,
            args,
            json!({"isError":true,"content":[{"type":"text","text":"Rate limit"}]}),
        )
        .unwrap();
        assert_eq!(app.result.as_ref().unwrap().value, before);
        assert!(matches!(app.mode, Mode::Result));
        assert!(app.history.is_empty());
    }
    #[test]
    fn cached_tools_cannot_run_after_disappearing_on_reconnect() {
        let mut app = app();
        app.rediscovered = true;
        app.mode = Mode::Result;
        let policy = Policy {
            approved_reads: ["browse".into()].into_iter().collect(),
            ..Default::default()
        };
        app.open(entry(json!({"type":"object"})), json!({}), &policy, false);
        assert!(matches!(app.mode, Mode::Result));
        assert!(app.status.contains("no longer available"));
    }
    #[test]
    fn local_filter_keeps_action_bindings_and_blocks_empty_selection() {
        let p = Profile::load(std::path::Path::new("profiles/mock-library.toml")).unwrap();
        let mut app = app();
        app.entries = p
            .views
            .iter()
            .map(|v| Entry {
                title: v.title.clone(),
                description: String::new(),
                schema: json!({"type":"object"}),
                kind: Kind::Tool(json!({"name":v.tool})),
                view: Some(v.clone()),
            })
            .collect();
        app.result = Some(ResultPage {
            entry: app.entries[0].clone(),
            args: json!({}),
            value: json!({"structuredContent":{"items":[{"key":"systems","label":"Systems"},{"key":"fiction","label":"Fiction"}]}}),
            row: 0,
            filter: String::new(),
            scroll: 0,
            raw: false,
        });
        app.buffer = "fiction".into();
        app.apply_filter().unwrap();
        assert_eq!(app.result.as_ref().unwrap().row, 1);
        let policy = Policy {
            approved_reads: ["books".into()].into_iter().collect(),
            ..Default::default()
        };
        app.open_action(None, &policy).unwrap();
        assert!(matches!(&app.mode,Mode::Pending{args,..} if args["shelf"]=="fiction"));
        app.buffer = "absent".into();
        app.apply_filter().unwrap();
        assert!(app.open_action(None, &policy).is_err());
        app.buffer.clear();
        app.apply_filter().unwrap();
        assert!(app.open_action(None, &policy).is_ok());
    }
    #[test]
    fn nested_forms_preserve_unknown_values_and_cancel_without_creating_objects() {
        let mut app = app();
        let schema = json!({"type":"object","properties":{
            "options":{"type":"object","properties":{"public":{"type":"boolean","default":false}}},
            "tags":{"type":"array","items":{"type":"string"}}
        }});
        app.form_args = json!({"options":{"public":false,"unknown":42},"tags":["first","second"]});
        app.fields = schema::fields(&schema, &app.form_args);
        assert!(app.enter_container().unwrap());
        app.fields[0].toggle();
        app.prepare(app.arguments().unwrap(), &Policy::default())
            .unwrap();
        assert!(matches!(app.mode, Mode::Form));
        assert_eq!(
            app.arguments().unwrap()["options"],
            json!({"public":true,"unknown":42})
        );
        app.field = 1;
        assert!(app.enter_container().unwrap());
        app.fields.remove(0);
        app.fields
            .push(schema::array_field(1, &json!({"type":"string"})));
        assert!(app.arguments().is_err());
        app.fields[1].set(json!("third"));
        app.prepare(app.arguments().unwrap(), &Policy::default())
            .unwrap();
        assert_eq!(app.arguments().unwrap()["tags"], json!(["second", "third"]));
        app.field = 0;
        app.fields[0].unset();
        assert!(app.enter_container().unwrap());
        app.fields[0].toggle();
        app.leave_container(None).unwrap();
        assert!(app.arguments().unwrap().get("options").is_none());
    }
    #[test]
    fn nested_arrays_and_raw_values_return_to_parent_without_execution() {
        let mut app = app();
        let schema = json!({"properties":{"rows":{"type":"array","items":{"type":"object","properties":{"enabled":{"type":"boolean"}}}}}});
        app.form_args = json!({"rows":[{"enabled":false,"retained":7}]});
        app.fields = schema::fields(&schema, &app.form_args);
        assert!(app.enter_container().unwrap());
        assert!(app.enter_container().unwrap());
        app.fields[0].toggle();
        app.prepare(app.arguments().unwrap(), &Policy::default())
            .unwrap();
        assert_eq!(app.form_stack.len(), 1);
        assert!(app.prepare(json!({}), &Policy::default()).is_err());
        app.prepare(app.arguments().unwrap(), &Policy::default())
            .unwrap();
        assert!(app.form_stack.is_empty());
        assert!(matches!(app.mode, Mode::Form));
        assert_eq!(
            app.arguments().unwrap(),
            json!({"rows":[{"enabled":true,"retained":7}]})
        );
    }
    #[test]
    fn configured_theme_reaches_panes_selection_header_and_status() {
        use mcp_tui::settings::{Rgb, Settings};
        use ratatui::{Terminal, backend::TestBackend, style::Color};
        let settings: Settings = toml::from_str(include_str!("../examples/config.toml")).unwrap();
        let mut app = app();
        app.styles = (&settings.theme).into();
        let mut item = entry(json!({}));
        item.kind = Kind::Resource("fixture://guide".into());
        app.entries.push(item);
        let mut terminal = Terminal::new(TestBackend::new(120, 32)).unwrap();
        draw(&mut terminal, &app, "Theme fixture", true).unwrap();
        let buffer = terminal.backend().buffer();
        let rgb = |Rgb(r, g, b)| Color::Rgb(r, g, b);
        assert_eq!(buffer[(0, 0)].fg, rgb(settings.theme.accent));
        assert_eq!(buffer[(0, 0)].bg, rgb(settings.theme.background));
        assert_eq!(buffer[(0, 3)].symbol(), "╭");
        assert_eq!(buffer[(0, 3)].fg, rgb(settings.theme.border));
        assert_eq!(buffer[(1, 4)].fg, rgb(settings.theme.selection_foreground));
        assert_eq!(buffer[(1, 4)].bg, rgb(settings.theme.selection_background));
        assert_eq!(buffer[(0, 31)].fg, rgb(settings.theme.status));
    }
}
