use super::*;
pub(super) fn header(
    frame: &mut ratatui::Frame,
    app: &App,
    area: ratatui::layout::Rect,
    title: &str,
    read_only: bool,
) {
    frame.render_widget(
        Paragraph::new(clean(&format!(
            "mcp-tui · {title} · {} · {} · F5 Reconnect · F6 Profiles\n{}",
            app.connection,
            if read_only {
                "READ ONLY"
            } else {
                "Approved reads run directly"
            },
            app.destination
        )))
        .style(app.styles.accent)
        .block(app.styles.block(Borders::BOTTOM)),
        area,
    );
}
pub(super) fn footer(frame: &mut ratatui::Frame, app: &App, area: ratatui::layout::Rect) {
    let hints = if app.focused_pane() == PaneFocus::Navigation {
        "j/k Move · Enter Open · F2 Arguments · / Search · Tab Content · F4 Hide".into()
    } else if matches!(app.mode, Mode::Result) {
        let actions = app
            .result
            .as_ref()
            .and_then(|p| p.entry.view.as_ref())
            .map(|v| {
                v.actions
                    .iter()
                    .map(|a| {
                        format!(
                            "{} {}",
                            if v.default_action.as_deref() == Some(&a.key) {
                                format!("Enter/{}", a.key)
                            } else {
                                a.key.clone()
                            },
                            a.title
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(" · ")
            })
            .unwrap_or_default();
        format!(
            "{actions} · Ctrl+F Filter · / Search · R Refresh · ] More · [ Prev · F2 Args · b Back"
        )
    } else {
        "j/k Move · Enter Open · F2 Arguments · / Search · ? Help · Esc Back · q Quit".into()
    };
    frame.render_widget(
        Paragraph::new(clean(&format!("{}\n{hints} · Tab Panes", app.status)))
            .wrap(Wrap { trim: false })
            .style(app.styles.status)
            .block(app.styles.block(Borders::TOP)),
        area,
    );
}
