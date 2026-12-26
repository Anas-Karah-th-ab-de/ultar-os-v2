//! The on-screen keyboard's widget tree: an optional row of word suggestions above the rows
//! of the page shown, each key a button as high as its row, weighted by its width in key units
//! (`ultar-ime`).

use super::Keyboard;
use crate::view::{new_ui, Look, Target, View};
use ultar_i18n::Translator;
use ultar_ime::{Act, Lang, Shift};
use ultar_ui::geom::Size;
use ultar_ui::layout::{CrossAlign, Flex, Padding, Sizing};
use ultar_ui::tokens::Space;
use ultar_ui::ui::UiError;
use ultar_ui::widgets::{Button, ButtonVariant, Label};

/// On a surface narrower than this – a phone – the keys stand closer together.
const NARROW: f32 = 600.0;

/// The keyboard on a surface of `size`.
pub fn build(k: &Keyboard, look: Look, size: Size, tr: &Translator) -> Result<View, UiError> {
    let mut look = look;
    // The keys keep the layout's direction: Arabic right to left, Latin left to right.
    look.lang = match k.lang {
        Lang::Ar => ultar_i18n::Lang::Ar,
        Lang::En => ultar_i18n::Lang::En,
        Lang::De => ultar_i18n::Lang::De,
    };
    let mut ui = new_ui(look, size, tr)?;
    let gap = if size.w < NARROW {
        Space::S4
    } else {
        Space::S8
    };
    ui.set_root_flex(Flex::column().padding(Padding::all(gap)).gap(Space::S8));
    let keys = Flex::row().gap(gap).cross(CrossAlign::Stretch);
    let mut view = View::new(ui);
    let root = view.ui.root();
    let suggestions = k.suggestions();
    if !suggestions.is_empty() {
        let row = view
            .ui
            .add_sized(root, Flex::row().gap(Space::S8), Sizing::grow(1))?;
        for (i, word) in suggestions.iter().enumerate() {
            let button = Button::new(Label::data(word)).variant(ButtonVariant::Quiet);
            let node = view.ui.add_sized(row, button, Sizing::grow(1))?;
            view.mark(node, Target::OskSuggestion(i));
        }
    }
    for (r, row) in k.rows().iter().enumerate() {
        let line = view.ui.add_sized(root, keys, Sizing::grow(1))?;
        for (i, key) in row.keys.iter().enumerate() {
            let label = match key.act {
                // (its whole name stands on the space bar)
                Act::Lang => Label::key(format!("desk.kbd.short.{}", k.lang.code())),
                _ => Label::data(&caption(k, &key.act, &key.label)),
            };
            let mut button = Button::new(label).key();
            if key.act == Act::Action {
                button = button.variant(ButtonVariant::Primary);
            }
            let grow = (key.weight * 10.0).round().clamp(1.0, 255.0) as u8;
            let node = view.ui.add_sized(line, button, Sizing::grow(grow))?;
            view.mark(node, Target::OskKey(r, i));
        }
    }
    Ok(view)
}

/// What a key shows: its label, or a sign for the keys without one.
fn caption(k: &Keyboard, act: &Act, label: &str) -> String {
    match act {
        Act::Shift if k.shift == Shift::Lock => "⇪".to_owned(),
        Act::Shift => "⇧".to_owned(),
        Act::Backspace => "⌫".to_owned(),
        Act::Action => "↵".to_owned(),
        _ if label.is_empty() => " ".to_owned(),
        _ => label.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_ui::tokens::ThemeKind;
    use ultar_ui::widgets::Widget;

    #[test]
    fn every_key_and_suggestion_is_a_target() {
        let tr = crate::i18n::translator(ultar_i18n::Lang::En).unwrap();
        let mut k = Keyboard::default();
        k.ime_state(true, 0);
        let look = Look::new(ultar_i18n::Lang::En, ThemeKind::Dark);
        let view = build(&k, look, Size::new(800.0, 320.0), &tr).unwrap();
        let keys: usize = k.rows().iter().map(|r| r.keys.len()).sum();
        assert_eq!(view.targets.len(), keys, "no suggestions without a word");
        assert!(view.node(&Target::OskKey(0, 0)).is_some());
        k.press(&Act::Lang);
        k.press(&Act::Text("t".into()));
        let view = build(&k, look, Size::new(800.0, 320.0), &tr).unwrap();
        assert!(view.node(&Target::OskSuggestion(0)).is_some());
    }

    /// "…" stood on every key of a phone: the padding of a button is wider than such a key
    /// (found 26.12.2026). Each sign has its room, and a key is as high as a finger needs.
    #[test]
    fn every_sign_fits_on_its_key_also_on_a_phone() {
        let tr = crate::i18n::translator(ultar_i18n::Lang::En).unwrap();
        let look = Look::new(ultar_i18n::Lang::En, ThemeKind::Dark);
        for lang in [Lang::Ar, Lang::En, Lang::De] {
            for size in [Size::new(360.0, 304.0), Size::new(1920.0, 432.0)] {
                let mut k = Keyboard::default();
                k.ime_state(true, 0);
                k.lang = lang;
                let mut view = build(&k, look, size, &tr).unwrap();
                view.ui.layout();
                let mut free = new_ui(look, Size::new(4000.0, 400.0), &tr).unwrap();
                for (node, target) in &view.targets {
                    let Some(Widget::Button(key)) = view.ui.widget(*node) else {
                        panic!("{target:?}");
                    };
                    let alone = free.add(free.root(), Flex::row()).unwrap();
                    let alone = free.add(alone, key.clone()).unwrap();
                    free.layout();
                    let (needs, has) = (free.rect(alone).unwrap(), view.ui.rect(*node).unwrap());
                    let sign = key.label.resolve(&tr);
                    let sign = sign.trim_matches(['\u{2068}', '\u{2069}']);
                    // (a button is never narrower than 32 on its own; a letter needs less)
                    let letter = sign.chars().count() == 1 && has.w >= 28.0;
                    let wide = letter || needs.w <= has.w + 0.5;
                    assert!(wide, "{lang:?} {size:?} {sign}: {needs:?} on {has:?}");
                    assert!(has.h >= 44.0, "{lang:?} {size:?} {sign}: {has:?}");
                }
            }
        }
    }
}
