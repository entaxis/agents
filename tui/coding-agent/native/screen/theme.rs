//! Terminal palettes and the one local display preference shared by all chats.
use super::Ink::{self, *};
use crossterm::{
    queue,
    style::{Attribute, Color, SetAttribute, SetBackgroundColor, SetForegroundColor},
};
use std::{
    env, fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Default, PartialEq, Eq, Hash, Debug)]
pub(in crate::native) enum Theme {
    #[default]
    Terminal,
    Dark,
    Light,
    Warm,
    Mono,
}

impl Theme {
    pub const ALL: [Self; 5] = [
        Self::Terminal,
        Self::Dark,
        Self::Light,
        Self::Warm,
        Self::Mono,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Terminal => "terminal",
            Self::Dark => "dark",
            Self::Light => "light",
            Self::Warm => "warm",
            Self::Mono => "mono",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|t| t.name() == name)
    }

    fn state_file() -> Option<PathBuf> {
        let root = env::var_os("XDG_STATE_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| {
                env::var_os("HOME")
                    .map(PathBuf::from)
                    .filter(|p| p.is_absolute())
                    .map(|p| p.join(".local/state"))
            })?;
        Some(root.join("entaxis/agents/theme"))
    }

    pub fn load() -> Self {
        Self::state_file()
            .as_deref()
            .and_then(Self::read)
            .unwrap_or_default()
    }

    fn read(path: &Path) -> Option<Self> {
        let file = fs::File::open(path).ok()?;
        let mut name = String::new();
        file.take(32).read_to_string(&mut name).ok()?;
        Self::parse(name.trim())
    }

    pub fn save(self) -> io::Result<()> {
        self.write(&Self::state_file().ok_or_else(|| io::Error::other("no state directory"))?)
    }

    fn write(self, path: &Path) -> io::Result<()> {
        let dir = path
            .parent()
            .ok_or_else(|| io::Error::other("no parent directory"))?;
        fs::create_dir_all(dir)?;
        let mut file = tempfile::NamedTempFile::new_in(dir)?;
        writeln!(file, "{}", self.name())?;
        file.persist(path)?;
        Ok(())
    }

    pub(super) fn effective(self, no_color: bool) -> Self {
        if no_color { Self::Mono } else { self }
    }

    pub(super) fn apply(self, out: &mut impl Write, ink: Ink) -> io::Result<()> {
        queue!(out, SetAttribute(Attribute::Reset))?;
        let index = |terminal, dark, light, warm| match self {
            Self::Terminal => terminal,
            Self::Dark => dark,
            Self::Light => light,
            Self::Warm => warm,
            Self::Mono => unreachable!(),
        };
        if self != Self::Mono {
            if self != Self::Terminal {
                queue!(
                    out,
                    SetBackgroundColor(Color::AnsiValue(index(0, 233, 255, 235)))
                )?;
            }
            if self != Self::Terminal || !matches!(ink, Body | Strong | Emphasis) {
                let fg = match ink {
                    Body | Strong | Emphasis => index(0, 253, 234, 223),
                    Quiet | Ghost | Struck => index(245, 246, 241, 248),
                    Accent | Selected => index(79, 80, 30, 215),
                    Literal => index(150, 150, 28, 150),
                    Muted | Link => index(110, 110, 24, 180),
                    Warning | Number => index(221, 221, 130, 221),
                    Error => index(210, 210, 160, 203),
                    Keyword => index(177, 177, 91, 174),
                };
                queue!(out, SetForegroundColor(Color::AnsiValue(fg)))?;
            }
        }
        let attribute = match ink {
            Strong | Accent | Error => Attribute::Bold,
            Selected => Attribute::Reverse,
            Ghost | Emphasis => Attribute::Italic,
            Struck => Attribute::CrossedOut,
            Link => Attribute::Underlined,
            Quiet if self == Self::Mono => Attribute::Dim,
            _ => return Ok(()),
        };
        queue!(out, SetAttribute(attribute))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_known_preferences_round_trip_in_an_isolated_state_directory() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("entaxis/agents/theme");
        assert_eq!(Theme::read(&file), None);
        for theme in Theme::ALL {
            theme.write(&file).unwrap();
            assert_eq!(Theme::read(&file), Some(theme));
        }
        fs::write(&file, "unknown").unwrap();
        assert_eq!(Theme::read(&file), None);
    }

    #[test]
    fn no_color_disables_every_palette_including_selection_and_code() {
        for theme in Theme::ALL {
            let mut out = Vec::new();
            for ink in [Body, Accent, Selected, Quiet, Keyword, Literal, Number] {
                theme.effective(true).apply(&mut out, ink).unwrap();
            }
            let ansi = String::from_utf8(out).unwrap();
            assert!(!ansi.contains("[38;") && !ansi.contains("[48;"));
            assert!(ansi.contains("[7m"));
        }
    }
}
