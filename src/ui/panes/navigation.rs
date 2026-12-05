use super::*;
pub(super) fn draw(frame: &mut ratatui::Frame, app: &App, area: ratatui::layout::Rect) {
    let visible = app.visible();
    let items: Vec<_> = visible
        .iter()
        .map(|i| {
            let entry = &app.entries[*i];
            let label = if matches!(entry.kind, Kind::ToolsGroup) {
                format!(
                    "{} {}",
                    if app.tools_expanded { "▾" } else { "▸" },
                    entry.title
                )
            } else if matches!(entry.kind, Kind::Tool(_)) && entry.view.is_none() {
                format!("  {}", entry.title)
            } else {
                entry.title.clone()
            };
            ListItem::new(clean(&label))
        })
        .collect();
    let mut state = ListState::default().with_selected(Some(app.selected));
    frame.render_stateful_widget(
        List::new(items)
            .block(
                app.styles
                    .pane(app.focused_pane() == PaneFocus::Navigation)
                    .title("Navigation"),
            )
            .highlight_style(if app.focused_pane() == PaneFocus::Navigation {
                app.styles.selection
            } else {
                app.styles.base
            }),
        area,
        &mut state,
    );
}
