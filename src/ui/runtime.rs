use super::*;

struct Restore;
impl Drop for Restore {
    fn drop(&mut self) {
        ratatui::restore();
    }
}

pub(crate) async fn run(
    mut client: Client,
    catalog: Catalog,
    mut profile: Option<Profile>,
    mut policy: Policy,
    destination: String,
    settings: mcp_tui::settings::Settings,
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
        styles: (&settings.theme).into(),
        focus: if settings.layout.navigation_visible {
            PaneFocus::Navigation
        } else {
            PaneFocus::Content
        },
        layout: settings.layout,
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
        let outcome = actions::handle(app, key, policy);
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
