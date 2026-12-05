use super::*;
use mcp_tui::settings::NavigationSide;
use ratatui::layout::Rect;

pub(super) fn body(area: Rect, app: &App) -> (Rect, Rect) {
    // On small terminals, show the focused pane rather than an invisible focus target.
    if area.width < 80 || !app.layout.navigation_visible {
        return match app.focused_pane() {
            PaneFocus::Navigation => (area, Rect::default()),
            PaneFocus::Content => (Rect::default(), area),
        };
    }
    let widths = match app.layout.navigation_side {
        NavigationSide::Left => [
            Constraint::Percentage(app.layout.navigation_width),
            Constraint::Min(1),
        ],
        NavigationSide::Right => [
            Constraint::Min(1),
            Constraint::Percentage(app.layout.navigation_width),
        ],
    };
    let panes = Layout::horizontal(widths).split(area);
    match app.layout.navigation_side {
        NavigationSide::Left => (panes[0], panes[1]),
        NavigationSide::Right => (panes[1], panes[0]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn configured_side_width_and_narrow_focus_have_no_hidden_target() {
        let mut app = crate::ui::tests::app();
        let area = Rect::new(0, 3, 100, 24);
        app.layout.navigation_width = 40;
        app.layout.navigation_side = NavigationSide::Right;
        let (navigation, content) = body(area, &app);
        assert_eq!(navigation.width, 40);
        assert_eq!(navigation.x, 60);
        assert_eq!(content.width, 60);
        let narrow = Rect::new(0, 3, 60, 24);
        assert_eq!(body(narrow, &app), (narrow, Rect::default()));
        app.toggle_focus();
        assert_eq!(body(narrow, &app), (Rect::default(), narrow));
        app.layout.navigation_visible = false;
        assert_eq!(body(area, &app), (Rect::default(), area));
        app.toggle_focus();
        assert_eq!(body(area, &app), (area, Rect::default()));
    }
}
