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
    /// Text this many times larger ([`crate::look::MOST_TEXT`] at most).
    pub text_scale: f32,
    /// The palette of high contrast.
    pub high_contrast: bool,
}

/// Text of the phone's shell grows this much at most: its bars, tiles and rows keep their places.
/// The app windows grow further.
pub const MOST_TEXT: f32 = 1.25;

impl Look {
    /// A phone: touch, scale 1.
    pub fn phone(lang: Lang, theme: ThemeKind) -> Look {
        Look {
            lang,
            theme,
            scale: 1.0,
            mode: InputMode::Touch,
            text_scale: 1.0,
            high_contrast: false,
        }
    }
}
