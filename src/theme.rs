use std::env;
use std::path::PathBuf;

use anyhow::{Context, Result};
use ratatui::style::Color;

#[derive(Clone, Copy)]
pub struct Palette {
    pub bg: Color,
    pub fg: Color,
    pub muted: Color,
    pub disabled: Color,
    pub green: Color,
    pub yellow: Color,
    pub cyan: Color,
    pub orange: Color,
    pub purple: Color,
    pub selection_bg: Color,
    pub input_active_bg: Color,
    pub input_active_fg: Color,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ThemeKind {
    Monokai,
    TokyoMidnight,
}

impl ThemeKind {
    pub fn as_str(self) -> &'static str {
        match self {
            ThemeKind::Monokai => "Monokai",
            ThemeKind::TokyoMidnight => "Tokyo Midnight",
        }
    }

    pub fn toggled(self) -> Self {
        match self {
            ThemeKind::Monokai => ThemeKind::TokyoMidnight,
            ThemeKind::TokyoMidnight => ThemeKind::Monokai,
        }
    }

    pub fn from_raw(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "monokai" => Some(ThemeKind::Monokai),
            "tokyo-midnight" | "tokyo_midnight" | "tokyomidnight" | "tokyo midnight" => {
                Some(ThemeKind::TokyoMidnight)
            }
            _ => None,
        }
    }

    pub fn as_config_value(self) -> &'static str {
        match self {
            ThemeKind::Monokai => "monokai",
            ThemeKind::TokyoMidnight => "tokyo-midnight",
        }
    }
}

const THEME_ENV_VAR: &str = "AUTOMERGE_TUI_THEME";

fn theme_config_path() -> Option<PathBuf> {
    if let Ok(xdg) = env::var("XDG_CONFIG_HOME") {
        let xdg = xdg.trim();
        if !xdg.is_empty() {
            return Some(PathBuf::from(xdg).join("automerge-tui").join("theme"));
        }
    }

    env::var("HOME")
        .ok()
        .map(|home| PathBuf::from(home).join(".config").join("automerge-tui").join("theme"))
}

fn load_theme_from_config() -> Option<ThemeKind> {
    let path = theme_config_path()?;
    let raw = std::fs::read_to_string(path).ok()?;
    ThemeKind::from_raw(&raw)
}

pub fn load_initial_theme() -> ThemeKind {
    if let Ok(raw) = env::var(THEME_ENV_VAR) {
        if let Some(theme) = ThemeKind::from_raw(&raw) {
            return theme;
        }
    }

    load_theme_from_config().unwrap_or(ThemeKind::Monokai)
}

pub fn save_theme_to_config(theme: ThemeKind) -> Result<()> {
    let Some(path) = theme_config_path() else {
        anyhow::bail!("Could not resolve config directory");
    };

    let Some(parent) = path.parent() else {
        anyhow::bail!("Could not resolve config parent directory");
    };

    std::fs::create_dir_all(parent)
        .with_context(|| format!("Failed to create config directory at {}", parent.display()))?;
    std::fs::write(&path, theme.as_config_value())
        .with_context(|| format!("Failed to write theme config at {}", path.display()))?;
    Ok(())
}

pub fn palette(theme: ThemeKind) -> Palette {
    match theme {
        ThemeKind::Monokai => Palette {
            bg: Color::Rgb(39, 40, 34),
            fg: Color::Rgb(248, 248, 242),
            muted: Color::Rgb(117, 113, 94),
            disabled: Color::Rgb(97, 94, 84),
            green: Color::Rgb(166, 226, 46),
            yellow: Color::Rgb(230, 219, 116),
            cyan: Color::Rgb(102, 217, 239),
            orange: Color::Rgb(253, 151, 31),
            purple: Color::Rgb(174, 129, 255),
            selection_bg: Color::Rgb(73, 72, 62),
            input_active_bg: Color::Rgb(230, 219, 116),
            input_active_fg: Color::Rgb(39, 40, 34),
        },
        ThemeKind::TokyoMidnight => Palette {
            bg: Color::Rgb(26, 27, 38),
            fg: Color::Rgb(192, 202, 245),
            muted: Color::Rgb(86, 95, 137),
            disabled: Color::Rgb(65, 72, 104),
            green: Color::Rgb(158, 206, 106),
            yellow: Color::Rgb(224, 175, 104),
            cyan: Color::Rgb(125, 207, 255),
            orange: Color::Rgb(255, 158, 100),
            purple: Color::Rgb(187, 154, 247),
            selection_bg: Color::Rgb(41, 46, 66),
            input_active_bg: Color::Rgb(41, 46, 66),
            input_active_fg: Color::Rgb(224, 175, 104),
        },
    }
}
