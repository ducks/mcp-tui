use super::*;

#[derive(Clone)]
pub(super) enum Kind {
    ToolsGroup,
    Tool(Value),
    Resource(String),
    Prompt(String),
    Template,
}
#[derive(Clone)]
pub(super) struct Entry {
    pub(super) title: String,
    pub(super) description: String,
    pub(super) schema: Value,
    pub(super) kind: Kind,
    pub(super) view: Option<View>,
}
#[derive(Clone)]
pub(super) struct ResultPage {
    pub(super) entry: Entry,
    pub(super) value: Value,
    pub(super) args: Value,
    pub(super) row: usize,
    pub(super) filter: String,
    pub(super) scroll: u16,
    pub(super) raw: bool,
}
pub(super) enum Mode {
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
pub(super) struct FormFrame {
    pub(super) fields: Vec<Field>,
    pub(super) args: Value,
    pub(super) selected: usize,
    pub(super) item_schema: Option<Value>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PaneFocus {
    Navigation,
    Content,
}
pub(super) struct App {
    pub(super) focus: PaneFocus,
    pub(super) layout: mcp_tui::settings::PaneLayout,
    pub(super) styles: crate::theme::Styles,
    pub(super) entries: Vec<Entry>,
    pub(super) selected: usize,
    pub(super) tools_expanded: bool,
    pub(super) rediscovered: bool,
    pub(super) filter: String,
    pub(super) mode: Mode,
    pub(super) fields: Vec<Field>,
    pub(super) form_stack: Vec<FormFrame>,
    pub(super) item_schema: Option<Value>,
    pub(super) form_args: Value,
    pub(super) field: usize,
    pub(super) buffer: String,
    pub(super) active: Option<Entry>,
    pub(super) result: Option<ResultPage>,
    pub(super) history: Vec<ResultPage>,
    pub(super) raw: bool,
    pub(super) refreshing: bool,
    pub(super) scroll: u16,
    pub(super) status: String,
    pub(super) destination: String,
    pub(super) connection: String,
}
impl App {
    pub(super) fn focused_pane(&self) -> PaneFocus {
        match self.mode {
            Mode::Browse | Mode::Result => self.focus,
            Mode::Search => PaneFocus::Navigation,
            _ => PaneFocus::Content,
        }
    }
    pub(super) fn toggle_focus(&mut self) {
        if !matches!(self.mode, Mode::Browse | Mode::Result) {
            return;
        }
        self.focus = match self.focus {
            PaneFocus::Navigation => PaneFocus::Content,
            PaneFocus::Content => PaneFocus::Navigation,
        };
    }

    pub(super) fn visible(&self) -> Vec<usize> {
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
    pub(super) fn open(&mut self, mut entry: Entry, mut args: Value, policy: &Policy, edit: bool) {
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
        self.focus = PaneFocus::Content;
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
    pub(super) fn selected_entry(&self) -> Option<Entry> {
        self.visible()
            .get(self.selected)
            .map(|i| self.entries[*i].clone())
    }
    pub(super) fn open_action(&mut self, key: Option<&str>, policy: &Policy) -> Result<()> {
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
    pub(super) fn back(&mut self) {
        if let Some(previous) = self.history.pop() {
            self.scroll = previous.scroll;
            self.raw = previous.raw;
            self.active = Some(previous.entry.clone());
            self.result = Some(previous);
            self.mode = Mode::Result;
            self.focus = PaneFocus::Content;
            self.status.clear();
        } else {
            self.mode = Mode::Browse;
            self.focus = PaneFocus::Navigation;
        }
    }
    pub(super) fn refresh(&mut self, policy: &Policy) -> Result<()> {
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
    pub(super) fn more(&mut self, policy: &Policy) -> Result<()> {
        let page = self.result.as_ref().context("No result")?;
        let view = page.entry.view.as_ref().context("No pagination mapping")?;
        let args = browse::next(view, &page.args, &page.value)?;
        self.open(page.entry.clone(), args, policy, false);
        Ok(())
    }
    pub(super) fn begin_query(&mut self) -> Result<()> {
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
    pub(super) fn submit_query(&mut self, policy: &Policy) -> Result<()> {
        let page = self.result.as_ref().context("No result")?;
        let args = browse::query(
            page.entry.view.as_ref().context("No view")?,
            &page.args,
            &self.buffer,
        )?;
        self.open(page.entry.clone(), args, policy, false);
        Ok(())
    }
    pub(super) fn accept_result(&mut self, entry: Entry, args: Value, value: Value) -> Result<()> {
        if self.refreshing && value["isError"] == true {
            self.status = format!(
                "Refresh failed; previous result retained: {}",
                render::display(&value, None)
            );
            self.refreshing = false;
            self.mode = Mode::Result;
            self.focus = PaneFocus::Content;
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
        self.focus = PaneFocus::Content;
        self.raw = raw;
        self.scroll = scroll;
        Ok(())
    }
    pub(super) fn begin_filter(&mut self) -> Result<()> {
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
    pub(super) fn apply_filter(&mut self) -> Result<()> {
        let page = self.result.as_mut().context("No result")?;
        let view = page.entry.view.as_ref().context("No view")?;
        let indices = render::record_indices(&page.value, view, &self.buffer)?;
        page.filter = self.buffer.clone();
        if !indices.contains(&page.row) {
            page.row = indices.first().copied().unwrap_or(0);
        }
        self.scroll = 0;
        self.mode = Mode::Result;
        self.focus = PaneFocus::Content;
        self.status = format!(
            "{} loaded rows match · Ctrl+F to change/clear",
            indices.len()
        );
        Ok(())
    }
    pub(super) fn move_row(&mut self, down: bool) {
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
    pub(super) fn queue_switch(
        &mut self,
        next: Profile,
        read_only: bool,
        approve_stdio: bool,
    ) -> Result<()> {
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
    pub(super) fn install_profile(&mut self, catalog: &Catalog, profile: &Profile) {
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
        self.focus = PaneFocus::Navigation;
        self.connection = "Ready".into();
        self.status = "Connected to selected profile; no tools executed".into();
    }
    pub(super) fn enter_container(&mut self) -> Result<bool> {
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
    pub(super) fn leave_container(&mut self, value: Option<Value>) -> Result<()> {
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
    pub(super) fn arguments(&self) -> Result<Value> {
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
    pub(super) fn prepare(&mut self, args: Value, policy: &Policy) -> Result<()> {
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
pub(super) fn build_entries(catalog: &Catalog, profile: Option<&Profile>) -> Vec<Entry> {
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
