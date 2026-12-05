use super::*;

pub(super) fn handle(
    app: &mut App,
    key: crossterm::event::KeyEvent,
    policy: &Policy,
) -> Result<()> {
    if matches!(app.mode, Mode::Browse | Mode::Result) {
        if let Some(action) = super::keybindings::pane_action(key) {
            match action {
                super::keybindings::PaneAction::SwitchFocus => app.toggle_focus(),
                super::keybindings::PaneAction::ToggleNavigation => {
                    app.layout.navigation_visible = !app.layout.navigation_visible;
                    app.focus = if app.layout.navigation_visible {
                        PaneFocus::Navigation
                    } else {
                        PaneFocus::Content
                    };
                }
            }
            return Ok(());
        }
        if app.focus == PaneFocus::Navigation {
            return navigate(app, key, policy);
        }
        if matches!(app.mode, Mode::Browse) {
            match key.code {
                KeyCode::Down | KeyCode::Char('j') => app.scroll = app.scroll.saturating_add(1),
                KeyCode::Up | KeyCode::Char('k') => app.scroll = app.scroll.saturating_sub(1),
                KeyCode::Esc => app.focus = PaneFocus::Navigation,
                _ => {}
            }
            return Ok(());
        }
    }
    match &app.mode {
        Mode::Switching { .. } => unreachable!("Switch dispatched before input"),
        Mode::SwitchConfirm(next) => match key.code {
            KeyCode::Char('y') => app.queue_switch(*next.clone(), policy.read_only, true)?,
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
        Mode::Help => {
            app.mode = Mode::Browse;
            app.focus = PaneFocus::Navigation;
        }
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
                app.focus = PaneFocus::Navigation;
            }
            KeyCode::Enter => {
                app.mode = if app.result.is_some() {
                    Mode::Result
                } else {
                    Mode::Browse
                };
                app.focus = PaneFocus::Navigation;
            }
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
            KeyCode::Enter if key.modifiers.contains(KeyModifiers::ALT) => app.buffer.push('\n'),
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
                    app.status = "Saved private JSON file. It may contain sensitive data.".into();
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
                    app.focus = PaneFocus::Navigation;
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
            KeyCode::Esc => {
                app.mode = Mode::Browse;
                app.focus = PaneFocus::Navigation;
                app.focus = PaneFocus::Navigation;
            }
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
                let encoded = base64::engine::general_purpose::STANDARD.encode(text.as_bytes());
                print!("\x1b]52;c;{encoded}\x07");
                std::io::stdout().flush()?;
                app.status =
                    "Clipboard request sent; terminal support varies. e exports instead.".into();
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
        Mode::Browse => navigate(app, key, policy)?,
    }
    Ok(())
}

fn navigate(app: &mut App, key: crossterm::event::KeyEvent, policy: &Policy) -> Result<()> {
    match key.code {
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
        KeyCode::Up | KeyCode::Char('k') => app.selected = app.selected.saturating_sub(1),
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
    }
    Ok(())
}
