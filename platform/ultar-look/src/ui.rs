//! The look in an ultar-ui tree (feature `ui`).

use crate::auto::Theme;
use crate::look::{Look, SYSTEM_PACK};
use ultar_ui::tokens::{Accent, ThemeKind};
use ultar_ui::ui::Ui;

impl Look {
    /// The look a program shows now: its theme kind, accent and text size, and the theme pack
    /// in use by this program.
    pub fn from_kinds(theme: ThemeKind, accent: Accent, font_percent: u16) -> Look {
        Look {
            theme: match theme {
                ThemeKind::Dark => Theme::Dark,
                ThemeKind::Light => Theme::Light,
            },
            accent: accent.word(),
            font_percent: crate::font_percent(i64::from(font_percent)),
            pack: ultar_ui::pack::active().map_or_else(|| SYSTEM_PACK.to_owned(), |p| p.id.clone()),
        }
    }

    /// The toolkit's theme kind.
    pub fn theme_kind(&self) -> ThemeKind {
        match self.theme {
            Theme::Dark => ThemeKind::Dark,
            Theme::Light => ThemeKind::Light,
        }
    }

    /// The toolkit's accent.
    pub fn accent_kind(&self) -> Accent {
        Accent::parse(self.accent).unwrap_or_default()
    }

    /// Switches this program to the look's theme pack (an unknown or refused pack: the
    /// system's own look); `true` when the pack in use changed.
    pub fn switch_pack(&self, dirs: &[&str]) -> bool {
        ultar_ui::pack::switch_to(&self.pack, dirs)
    }

    /// Puts theme, accent and theme pack into `ui` (the pack from `dirs`); `true` when the
    /// pack changed (the tree is laid out and drawn again then). The text size stays with the
    /// caller: it combines it with `accessibility.large_text` (see [`Look::text_factor`]).
    pub fn apply_to(&self, ui: &mut Ui, dirs: &[&str]) -> bool {
        ui.set_theme(self.theme_kind());
        ui.set_accent(self.accent_kind());
        let pack = self.switch_pack(dirs);
        if pack {
            ui.invalidate_layout();
        }
        pack
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keys;
    use ultar_bus::messages::settings::SettingValue;
    use ultar_i18n::{Lang, Translator};
    use ultar_ui::paint::PaintEnv;
    use ultar_ui::tokens::InputMode;
    use ultar_ui::Size;

    fn text(t: &str) -> SettingValue {
        SettingValue::Text(t.into())
    }

    #[test]
    fn the_look_reaches_the_kinds() {
        let mut look = Look::default();
        assert_eq!(look.theme_kind(), ThemeKind::Dark);
        assert_eq!(look.accent_kind(), Accent::Gold);
        look.apply(keys::THEME_EFFECTIVE, &text("light"));
        look.apply(keys::ACCENT, &text("teal"));
        assert_eq!(look.theme_kind(), ThemeKind::Light);
        assert_eq!(look.accent_kind(), Accent::Teal);
    }

    #[test]
    fn a_shown_look_round_trips() {
        let look = Look::from_kinds(ThemeKind::Light, Accent::Purple, 130);
        assert_eq!(look.theme_kind(), ThemeKind::Light);
        assert_eq!(look.accent_kind(), Accent::Purple);
        assert_eq!(look.font_percent, 130);
        assert_eq!(look.pack, crate::SYSTEM_PACK, "no pack in use");
    }

    #[test]
    fn the_look_reaches_a_tree_and_back() {
        let env = PaintEnv::new(Lang::Ar, ThemeKind::Dark);
        let size = Size::new(100.0, 100.0);
        let mut ui = Ui::new(env, InputMode::Pointer, size, Translator::empty(Lang::Ar)).unwrap();
        let mut look = Look::default();
        look.apply(keys::THEME_EFFECTIVE, &text("light"));
        look.apply(keys::ACCENT, &text("blue"));
        assert!(
            !look.apply_to(&mut ui, &[]),
            "no pack installed: the system's look"
        );
        assert_eq!(ui.env().theme, ThemeKind::Light);
        assert_eq!(ui.env().accent, Accent::Blue);
        look.apply(keys::THEME_EFFECTIVE, &text("dark"));
        look.apply_to(&mut ui, &[]);
        assert_eq!(ui.env().theme, ThemeKind::Dark);
    }
}
