//! Terminal palettes. The settings of the app hold which one it uses.
use super::Ink::{self, *};
use crossterm::{
    queue,
    style::{Attribute, Color, SetAttribute, SetBackgroundColor, SetForegroundColor},
};
use std::io::{self, Write};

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
