//! Translate appearance data to Ratatui styles in one place.
use mcp_tui::settings::{BorderStyle, Rgb, Theme};
use ratatui::{
    style::{Color, Style},
    widgets::{Block, BorderType, Borders},
};

fn color(Rgb(r, g, b): Rgb) -> Color {
    Color::Rgb(r, g, b)
}
pub struct Styles {
    pub base: Style,
    pub accent: Style,
    pub status: Style,
    pub selection: Style,
    border: Style,
    border_type: BorderType,
}
impl From<&Theme> for Styles {
    fn from(theme: &Theme) -> Self {
        let base = Style::default()
            .fg(color(theme.foreground))
            .bg(color(theme.background));
        Self {
            base,
            accent: base.fg(color(theme.accent)),
            status: base.fg(color(theme.status)),
            selection: Style::default()
                .fg(color(theme.selection_foreground))
                .bg(color(theme.selection_background)),
            border: base.fg(color(theme.border)),
            border_type: match theme.border_style {
                BorderStyle::Plain => BorderType::Plain,
                BorderStyle::Rounded => BorderType::Rounded,
                BorderStyle::Double => BorderType::Double,
                BorderStyle::Thick => BorderType::Thick,
            },
        }
    }
}
impl Styles {
    pub fn pane(&self, focused: bool) -> Block<'static> {
        let block = self.block(Borders::ALL);
        if focused {
            block.border_style(self.accent)
        } else {
            block
        }
    }
    pub fn block(&self, borders: Borders) -> Block<'static> {
        Block::default()
            .borders(borders)
            .border_type(self.border_type)
            .border_style(self.border)
            .title_style(self.accent)
    }
}
