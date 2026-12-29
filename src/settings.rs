//! User preferences, kept in a small `key=value` file.
use crate::lang::{Language, Text};
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Theme {
    System,
    Light,
    Dark,
}

pub const ZOOMS: [(u32, Text); 4] =
    [(90, ("Küçük", "Small")), (100, ("Normal", "Normal")), (115, ("Büyük", "Large")), (130, ("Çok büyük", "Very large"))];

#[derive(Clone, PartialEq, Debug)]
pub struct Settings {
    pub language: Language,
    pub theme: Theme,
    /// Percent, one of `ZOOMS`.
    pub zoom: u32,
    /// Ask for administrator rights at every start.
    pub fast_start: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self { language: Language::System, theme: Theme::System, zoom: 100, fast_start: false }
    }
}

fn file() -> Option<PathBuf> {
    let base = if cfg!(windows) {
        PathBuf::from(std::env::var_os("APPDATA")?)
    } else if let Some(dir) = std::env::var_os("XDG_CONFIG_HOME") {
        dir.into()
    } else {
        PathBuf::from(std::env::var_os("HOME")?).join(".config")
    };
    Some(base.join("DiskGrove").join("settings.txt"))
}

impl Settings {
    /// Defaults when there is no file yet.
    pub fn load() -> Self {
        file().and_then(|f| std::fs::read_to_string(f).ok()).map_or_else(Self::default, |t| Self::parse(&t))
    }

    pub fn save(&self) -> std::io::Result<()> {
        let file = file().ok_or(std::io::ErrorKind::NotFound)?;
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(file, self.text())
    }

    /// Unknown lines and values are ignored.
    fn parse(text: &str) -> Self {
        let mut out = Self::default();
        for (key, value) in text.lines().filter_map(|l| l.split_once('=')) {
            match (key.trim(), value.trim()) {
                ("language", "system") => out.language = Language::System,
                ("language", "en") => out.language = Language::English,
                ("language", "tr") => out.language = Language::Turkish,
                ("theme", "system") => out.theme = Theme::System,
                ("theme", "light") => out.theme = Theme::Light,
                ("theme", "dark") => out.theme = Theme::Dark,
                ("zoom", v) => {
                    if let Some(z) = ZOOMS.iter().find(|z| z.0.to_string() == v) {
                        out.zoom = z.0;
                    }
                }
                ("fast_start", v) => out.fast_start = v == "true",
                _ => {}
            }
        }
        out
    }

    fn text(&self) -> String {
        let language = match self.language {
            Language::System => "system",
            Language::English => "en",
            Language::Turkish => "tr",
        };
        let theme = match self.theme {
            Theme::System => "system",
            Theme::Light => "light",
            Theme::Dark => "dark",
        };
        format!("language={language}\ntheme={theme}\nzoom={}\nfast_start={}\n", self.zoom, self.fast_start)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn survives_a_round_trip_and_nonsense() {
        let s = Settings { language: Language::Turkish, theme: Theme::Dark, zoom: 115, fast_start: true };
        assert_eq!(Settings::parse(&s.text()), s);
        assert_eq!(Settings::parse("language=xx\ntheme=mor\nzoom=0\n???\nfast_start="), Settings::default());
    }
}
