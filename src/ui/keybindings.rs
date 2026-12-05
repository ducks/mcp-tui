//! Pane shortcuts are interpreted only in browsing modes, never in editors.
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
pub(super) enum PaneAction {
    SwitchFocus,
    ToggleNavigation,
}
pub(super) fn pane_action(key: KeyEvent) -> Option<PaneAction> {
    match (key.code, key.modifiers) {
        (KeyCode::Tab, KeyModifiers::NONE)
        | (KeyCode::BackTab, KeyModifiers::SHIFT)
        | (KeyCode::BackTab, KeyModifiers::NONE) => Some(PaneAction::SwitchFocus),
        (KeyCode::F(4), KeyModifiers::NONE) => Some(PaneAction::ToggleNavigation),
        _ => None,
    }
}
