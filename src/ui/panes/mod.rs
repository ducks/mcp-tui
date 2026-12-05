use super::*;
mod chrome;
mod content;
mod layout;
mod navigation;
pub(super) fn draw<B: ratatui::backend::Backend>(
    terminal: &mut ratatui::Terminal<B>,
    app: &App,
    title: &str,
    read_only: bool,
) -> Result<()>
where
    B::Error: Send + Sync + 'static,
{
    terminal.draw(|frame| {
        let area = frame.area();
        frame.render_widget(Block::default().style(app.styles.base), area);
        if area.width < 48 || area.height < 12 {
            frame.render_widget(
                Paragraph::new("mcp-tui: enlarge terminal to at least 48 × 12. Ctrl+C exits."),
                area,
            );
            return;
        }
        let regions = Layout::vertical([
            Constraint::Length(3),
            Constraint::Min(3),
            Constraint::Length(3),
        ])
        .split(area);
        chrome::header(frame, app, regions[0], title, read_only);
        let (navigation_area, content_area) = layout::body(regions[1], app);
        if navigation_area.width > 0 {
            navigation::draw(frame, app, navigation_area);
        }
        if content_area.width > 0 {
            content::draw(frame, app, content_area);
        }
        chrome::footer(frame, app, regions[2]);
    })?;
    Ok(())
}
