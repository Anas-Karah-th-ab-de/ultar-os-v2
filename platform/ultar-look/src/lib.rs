//! `ultar-look` – the person's look in one place (plan UI-UMBAU B3, rule R1).
//!
//! Every `appearance.*` setting is read here and nowhere else: [`keys`] names them, [`auto`]
//! decides what the theme `auto` means at a time of day, [`Look::apply`] takes one setting into
//! the look. The settings service resolves `auto` with [`auto::resolve`] and announces the
//! theme in effect as [`keys::THEME_EFFECTIVE`] (`dark` | `light`); every program follows only
//! that key, so the shell, Settings, the system dialogs and every app show the same theme.
//!
//! With the feature `ui` a look is put into an `ultar_ui::ui::Ui` ([`Look::apply_to`]).
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, missing_docs)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

pub mod auto;
pub mod keys;
mod look;
#[cfg(feature = "ui")]
mod ui;

pub use auto::{Choice, Theme};
pub use look::{
    accent_word, font_percent, pack_id, text_scale, Look, ACCENTS, FONT_RANGE, LARGE_TEXT,
    MOST_TEXT, SYSTEM_PACK,
};
