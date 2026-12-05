use mcp_tui::settings::{Rgb, Settings};

#[test]
fn missing_settings_default_and_partial_themes_preserve_defaults() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    assert_eq!(
        Settings::load(&path).unwrap().theme.background,
        Rgb(15, 18, 24)
    );
    std::fs::write(&path, "[theme]\naccent = '#ABCdef'\n").unwrap();
    let settings = Settings::load(&path).unwrap();
    assert_eq!(settings.theme.accent, Rgb(171, 205, 239));
    assert_eq!(
        settings.theme.foreground,
        Settings::default().theme.foreground
    );
}
#[test]
fn settings_reject_typos_bad_colors_versions_and_oversized_files() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    for source in [
        "version=2",
        "[layout]\nnavigation_width=0",
        "[layout]\nnavigation_width=51",
        "[layout]\nnavigation_side='bottom'",
        "unknown=true",
        "[theme]\nacccent='#FFFFFF'",
        "[theme]\naccent='red'",
        "[theme]\naccent='#12XX00'",
        "[theme]\nborder_style='invisible'",
        "[server]\nurl='https://example.com'",
    ] {
        std::fs::write(&path, source).unwrap();
        assert!(Settings::load(&path).is_err(), "accepted {source}");
    }
    std::fs::write(&path, " ".repeat(65537)).unwrap();
    assert!(Settings::load(&path).is_err());
}
