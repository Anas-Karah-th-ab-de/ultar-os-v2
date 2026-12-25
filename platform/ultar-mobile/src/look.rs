//! How the shell looks: language, theme, scale, finger or pointer.

use ultar_ui::tokens::{InputMode, ThemeKind};
use ultar_ui::Lang;

/// How the shell looks.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
    /// Language (direction follows).
    pub lang: Lang,
    /// Theme.
    pub theme: ThemeKind,
    /// Device pixels per point.
    pub scale: f32,
    /// Finger or pointer.
    pub mode: InputMode,
}

impl Look {
    /// A phone: touch, scale 1.
    pub fn phone(lang: Lang, theme: ThemeKind) -> Look {
        Look {
            lang,
            theme,
            scale: 1.0,
            mode: InputMode::Touch,
        }
    }
}
