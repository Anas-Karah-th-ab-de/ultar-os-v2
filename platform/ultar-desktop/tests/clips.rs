//! The clipboard's history (Super+V, OFFEN-PLAN 11.14, draft board *ClipboardHistory*): what the
//! sheet shows and what its clicks and keys do.

mod common;

use common::shots::*;
use common::*;
use ultar_bus::messages::settings::SettingValue;
use ultar_desktop::model::clips::{Content, SETTING};
use ultar_desktop::model::Open;
use ultar_desktop::shell::Effect;
use ultar_desktop::view::Target;
use ultar_i18n::Lang;
use ultar_surface::proto::{CLIP_IMAGE_MIME, CLIP_TEXT_MIME};
use ultar_ui::event::Key;
use ultar_ui::tokens::ThemeKind;
use ultar_ui::widgets::Widget;

const SUPER_V: u16 = 47;

fn text(s: &str) -> Content {
    Content::of(CLIP_TEXT_MIME, s.as_bytes().to_vec()).unwrap()
}

fn picture() -> Content {
    let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
    png.extend([0, 0, 7, 128, 0, 0, 4, 56]);
    Content::of(CLIP_IMAGE_MIME, png).unwrap()
}

fn copied(h: &mut Harness, content: Content) {
    let out = h.shell.on_copied(content);
    h.apply(out);
}

fn super_v(h: &mut Harness) {
    let out = h.shell.on_shell_key_with(SUPER_V, false);
    h.apply(out);
}

/// Every text the open sheet shows (without the marks that keep a text's own direction).
fn said(h: &mut Harness) -> String {
    let tree = h.popup.as_mut().unwrap().view.ui.a11y_tree();
    let labels = (tree.iter()).flat_map(|n| [&n.name, &n.value, &n.description]);
    let texts: Vec<_> = (labels.flatten())
        .map(|l| l.resolve(&h.shell.tr).into_owned())
        .collect();
    texts.join("\n").replace(['\u{2068}', '\u{2069}'], "")
}

#[test]
fn super_v_shows_the_copies_and_a_click_pastes_one() {
    let mut h = Harness::new(Lang::En, ThemeKind::Dark);
    super_v(&mut h);
    assert_eq!(h.shell.d.open, Open::Clips);
    let page = said(&mut h);
    assert!(page.contains("Nothing copied yet"), "{page}");
    assert!(page.contains("Passwords never are"), "{page}");
    // what is copied meanwhile is there at once
    copied(&mut h, text("one\n  and two"));
    copied(&mut h, picture());
    let page = said(&mut h);
    assert!(page.contains("one and two"), "{page}");
    assert!(page.contains("Picture, 1920 × 1080"), "{page}");
    h.take();
    h.click_popup(Target::Clip(1));
    assert_eq!(h.take(), [Effect::PasteClip(1)]);
    assert_eq!(h.shell.d.open, Open::None);
    // a second press of the keys closes it
    super_v(&mut h);
    super_v(&mut h);
    assert_eq!(h.shell.d.open, Open::None);
}

#[test]
fn an_entry_is_pinned_forgotten_and_the_rest_cleared() {
    let mut h = Harness::new(Lang::De, ThemeKind::Dark);
    for s in ["eins", "zwei", "drei"] {
        copied(&mut h, text(s));
    }
    super_v(&mut h);
    h.take();
    h.click_popup(Target::ClipPin(1));
    assert_eq!(h.take(), [Effect::KeepClips]);
    let page = said(&mut h);
    assert!(page.contains("„eins“ lösen"), "{page}");
    assert!(
        page.find("eins") < page.find("drei"),
        "pinned first: {page}"
    );
    // (board ClipboardHistory: its pin stands on a ground of its own)
    let on = |id| {
        let view = &h.popup.as_ref().unwrap().view;
        let pin = view.node(&Target::ClipPin(id)).unwrap();
        matches!(view.ui.widget(pin), Some(Widget::IconButton(b)) if b.on)
    };
    assert_eq!([1, 2, 3].map(on), [true, false, false]);
    // Delete forgets the entry that has the keys, its button too
    let popup = &mut h.popup.as_mut().unwrap().view;
    let node = popup.node(&Target::Clip(2)).unwrap();
    popup.ui.focus(node).unwrap();
    h.key_popup(Key::Delete);
    assert!(h.shell.d.overview.clips.get(2).is_none());
    assert!(h.take().is_empty(), "it was not pinned");
    h.click_popup(Target::ClipsClear);
    let left: Vec<_> = h.shell.d.overview.clips.list().map(|c| c.id).collect();
    assert_eq!(left, [1]);
    // nothing but the pinned one is there: "Clear" says why it does nothing
    let popup = &h.popup.as_ref().unwrap().view;
    let clear = popup.node(&Target::ClipsClear).unwrap();
    assert!(popup.ui.is_disabled(clear));
    h.click_popup(Target::ClipForget(1));
    assert_eq!(h.take(), [Effect::KeepClips]);
    assert!(h.shell.d.overview.clips.is_empty());
}

#[test]
fn switched_off_it_says_so_and_offers_to_switch_on() {
    let mut h = Harness::new(Lang::De, ThemeKind::Dark);
    copied(&mut h, text("eins"));
    h.shell.d.overview.clips.switch(false);
    copied(&mut h, text("zwei"));
    super_v(&mut h);
    let page = said(&mut h);
    assert!(page.contains("Der Verlauf ist aus"), "{page}");
    assert!(!page.contains("eins") && !page.contains("zwei"), "{page}");
    h.take();
    h.click_popup(Target::ClipsOn);
    let on = Effect::Setting(SETTING.into(), SettingValue::Flag(true));
    assert_eq!(h.take(), [on]);
}

#[test]
fn the_sheet_looks_as_designed() {
    let mut problems = Vec::new();
    for (lang, theme) in VARIANTS {
        let mut h = Harness::new(lang, theme);
        let words = match lang {
            Lang::Ar => [
                "البوابة 14، الصعود 9:30",
                "info@example.org",
                "شارع الزيتون 12",
            ],
            _ => [
                "Gate 14, boarding at 9:30",
                "info@example.org",
                "12 Olive Street",
            ],
        };
        for s in words {
            copied(&mut h, text(s));
        }
        copied(&mut h, picture());
        copied(&mut h, text("fn main() {\n    println!(\"hello\");\n}\n"));
        h.shell.d.overview.clips.pin(3, true);
        super_v(&mut h);
        let popup = h.popup.as_mut().unwrap();
        let mut picture = blank_of(theme, popup.size);
        over(&mut picture, &mut popup.view, popup.size, (0, 0));
        check("clips", lang, theme, &picture, &mut problems);
    }
    assert!(problems.is_empty(), "{problems:#?}");
}
