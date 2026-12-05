//! User-owned appearance settings. Independent of services and terminal rendering.
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Deserializer};
use std::{io::Read, path::Path};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgb(pub u8, pub u8, pub u8);
impl<'de> Deserialize<'de> for Rgb {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        let value = String::deserialize(deserializer)?;
        if value.len() != 7
            || !value.starts_with('#')
            || !value[1..].bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Err(serde::de::Error::custom("color must be #RRGGBB"));
        }
        let number = u32::from_str_radix(&value[1..], 16).map_err(serde::de::Error::custom)?;
        Ok(Self(
            (number >> 16) as u8,
            (number >> 8) as u8,
            number as u8,
        ))
    }
}
#[derive(Clone, Copy, Debug, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BorderStyle {
    #[default]
    Plain,
    Rounded,
    Double,
    Thick,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Theme {
    pub background: Rgb,
    pub foreground: Rgb,
    pub accent: Rgb,
    pub border: Rgb,
    pub status: Rgb,
    pub selection_background: Rgb,
    pub selection_foreground: Rgb,
    pub border_style: BorderStyle,
}
impl Default for Theme {
    fn default() -> Self {
        Self {
            background: Rgb(15, 18, 24),
            foreground: Rgb(192, 192, 192),
            accent: Rgb(0, 255, 255),
            border: Rgb(192, 192, 192),
            status: Rgb(255, 255, 0),
            selection_background: Rgb(0, 255, 255),
            selection_foreground: Rgb(0, 0, 0),
            border_style: BorderStyle::Plain,
        }
    }
}
#[derive(Clone, Copy, Debug, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NavigationSide {
    #[default]
    Left,
    Right,
}
#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PaneLayout {
    pub navigation_width: u16,
    pub navigation_side: NavigationSide,
    pub navigation_visible: bool,
}
impl Default for PaneLayout {
    fn default() -> Self {
        Self {
            navigation_width: 28,
            navigation_side: NavigationSide::Left,
            navigation_visible: true,
        }
    }
}
#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    pub version: u32,
    pub theme: Theme,
    pub layout: PaneLayout,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            version: 1,
            theme: Theme::default(),
            layout: PaneLayout::default(),
        }
    }
}
impl Settings {
    pub fn load(path: &Path) -> Result<Self> {
        let file = match std::fs::File::open(path) {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Self::default());
            }
            Err(error) => {
                return Err(error)
                    .with_context(|| format!("Cannot read settings {}", path.display()));
            }
        };
        let mut source = String::new();
        file.take(65537).read_to_string(&mut source)?;
        ensure!(source.len() <= 65536, "Settings file exceeds 64 KiB");
        let settings: Self = toml::from_str(&source)
            .with_context(|| format!("Invalid settings {}", path.display()))?;
        ensure!(
            settings.version == 1,
            "Unsupported settings version; expected 1"
        );
        ensure!(
            (15..=50).contains(&settings.layout.navigation_width),
            "layout.navigation_width must be between 15 and 50 percent"
        );
        Ok(settings)
    }
}
