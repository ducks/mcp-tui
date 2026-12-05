use super::*;
pub(super) fn draw(frame: &mut ratatui::Frame, app: &App, area: ratatui::layout::Rect) {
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
            Mode::Help=>("Help".into(),"j/k or arrows: navigate focused pane\nTab / Shift+Tab: switch panes without fetching\nF4: hide/show navigation while browsing\nEnter: open tool/form field or toggle All tools\nF2: edit arguments before opening a view\nF5: reconnect and rediscover; no calls are retried\nF6: switch configured profiles; permissions stay destination-scoped\n/: filter navigation\nForm: Enter edit/choose/toggle, Space boolean, Delete unset, x submit, r raw JSON\nNested: x saves to parent, Esc discards; arrays: a adds, Delete removes\nEditor: Enter saves, Alt+Enter inserts newline\nConfirmation: y execute, n cancel\nResult: Ctrl+F filters loaded rows; j/k scroll/select, / server search, R refresh, ] more, [ previous page\nr raw, y copy, e export, b/Backspace back\nEnter: run the profile-defined default action\nProfile action keys appear below results\nEsc: back/cancel; Ctrl+C: quit\nq: quit outside editors\n\nUser-approved reads run directly on navigation. Other calls require confirmation. Tool annotations are advisory.\nProfiles cannot launch processes without approval or authorize calls.\nPrompts are retrieved as content, never sent to an LLM.".into()),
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
    let scroll = if matches!(app.mode, Mode::Result | Mode::Browse) {
        app.scroll
    } else {
        0
    };
    let mut tabular = false;
    if matches!(app.mode, Mode::Result)
        && !app.raw
        && let Some(page) = &app.result
        && page.value["isError"] != true
        && let Some(view) = &page.entry.view
        && matches!(view.renderer, Renderer::List | Renderer::Table)
        && let Ok(records) = render::records(&page.value, view)
    {
        let widths =
            vec![Constraint::Ratio(1, view.columns.len().max(1) as u32); view.columns.len().max(1)];
        let visible = render::record_indices(&page.value, view, &page.filter).unwrap_or_default();
        let rows = visible.iter().map(|i| &records[*i]).map(|record| {
            Row::new(if view.columns.is_empty() {
                vec![render::cell(Some(record))]
            } else {
                view.columns
                    .iter()
                    .map(|c| render::cell(record.pointer(&c.pointer)))
                    .collect()
            })
        });
        let header =
            Row::new(view.columns.iter().map(|c| clean(&c.title))).style(app.styles.accent);
        let mut selection =
            TableState::default().with_selected(visible.iter().position(|i| *i == page.row));
        frame.render_stateful_widget(
            Table::new(rows, widths)
                .header(header)
                .row_highlight_style(if app.focused_pane() == PaneFocus::Content {
                    app.styles.selection
                } else {
                    app.styles.base
                })
                .highlight_symbol("› ")
                .block(
                    app.styles
                        .pane(app.focused_pane() == PaneFocus::Content)
                        .title(clean(&heading)),
                ),
            area,
            &mut selection,
        );
        tabular = true;
    }
    if !tabular {
        frame.render_widget(
            Paragraph::new(clean(&body))
                .wrap(Wrap { trim: false })
                .scroll((scroll, 0))
                .block(
                    app.styles
                        .pane(app.focused_pane() == PaneFocus::Content)
                        .title(clean(&heading)),
                ),
            area,
        );
    }
}
