//! The person's look in an app window: the compositor tells every client the look the display
//! service follows (`Event::AppLook`, UI plan B3); the window puts it into its tree at once
//! through `ultar-look` – theme, accent, theme pack and text size – without a new start and
//! without a right on the bus. An app that follows the settings itself (Settings) switches it
//! off ([`super::UiWindow::set_follow_look`]).

use crate::proto::{AppEase, AppLook, Event};
use ultar_ui::event::Action;
use ultar_ui::ui::Ui;

impl super::UiWindow {
    /// Whether the window takes the person's look the compositor tells at once (standard:
    /// yes). An app that follows the settings itself and combines them (Settings: text size
    /// with `accessibility.large_text`) switches it off.
    pub fn set_follow_look(&mut self, on: bool) {
        self.app.own_look = !on;
    }

    /// The look or the accessibility settings of `event` taken into the tree (`None`: another
    /// event).
    pub(super) fn looked(&mut self, event: &Event) -> Option<Vec<Action>> {
        match event {
            Event::AppLook(look) if !self.app.own_look => {
                apply(&mut self.ui, look, &ultar_ui::pack::DIRS);
            }
            Event::AppEase(ease) if !self.app.own_look => take(&mut self.ui, *ease),
            Event::AppLook(_) | Event::AppEase(_) => {}
            _ => return None,
        }
        Some(Vec::new())
    }
}

/// The model look of the compositor's event (the words checked by `ultar-look`).
pub fn model(look: &AppLook) -> ultar_look::Look {
    ultar_look::Look {
        theme: if look.light {
            ultar_look::Theme::Light
        } else {
            ultar_look::Theme::Dark
        },
        accent: ultar_look::accent_word(&look.accent),
        font_percent: ultar_look::font_percent(i64::from(look.font_percent)),
        pack: ultar_look::pack_id(&look.pack),
    }
}

/// Puts `look` into `ui` (theme packs from `dirs`). The text size changes when the tree takes
/// it (100–200 %; smaller sizes hold from the next start, as the launcher hands them over).
pub fn apply(ui: &mut Ui, look: &AppLook, dirs: &[&str]) {
    let model = model(look);
    model.apply_to(ui, dirs);
    let factor = model.text_factor();
    if (1.0..=2.0).contains(&factor) {
        let _ = ui.set_text_scale(factor);
    }
}

/// Puts the accessibility settings of the app windows into `ui`.
pub fn take(ui: &mut Ui, ease: AppEase) {
    ui.set_high_contrast(ease.high_contrast);
    ui.set_reduce_motion(ease.reduce_motion);
    ui.set_double_click_ms(ease.double_click_ms);
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_ui::paint::PaintEnv;
    use ultar_ui::tokens::{Accent, InputMode, ThemeKind};
    use ultar_ui::{Lang, Size};

    #[test]
    fn the_look_of_the_compositor_reaches_the_tree() {
        let env = PaintEnv::new(Lang::Ar, ThemeKind::Dark);
        let tr = ultar_i18n::Translator::empty(Lang::Ar);
        let mut ui = Ui::new(env, InputMode::Pointer, Size::new(80.0, 60.0), tr).unwrap();
        let look = AppLook {
            light: true,
            accent: "teal".into(),
            font_percent: 150,
            pack: "ultar".into(),
        };
        apply(&mut ui, &look, &[]);
        assert_eq!(ui.env().theme, ThemeKind::Light);
        assert_eq!(ui.env().accent, Accent::Teal);
        assert!((ui.env().text_scale - 1.5).abs() < 0.001);
        let dark = AppLook {
            light: false,
            accent: "pink".into(),
            ..look
        };
        apply(&mut ui, &dark, &[]);
        assert_eq!(ui.env().theme, ThemeKind::Dark);
        assert_eq!(
            ui.env().accent,
            Accent::Gold,
            "an unknown accent: the standard"
        );
        take(
            &mut ui,
            AppEase {
                high_contrast: true,
                reduce_motion: true,
                double_click_ms: 900,
            },
        );
        assert!(ui.env().high_contrast && ui.reduce_motion());
        assert_eq!(ui.double_click_ms(), 900);
        take(&mut ui, AppEase::default());
        assert!(!ui.env().high_contrast && !ui.reduce_motion());
        assert_eq!(ui.double_click_ms(), 500);
    }
}
