//! The short messages at the bottom of the window are read whole: a toast has one line and
//! shortens what does not fit, so none of the fixed texts may need that – in no language, on a
//! wide window and on a phone, with the button it has.
#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use ultar_i18n::Lang;
use ultar_ui::audit;
use ultar_ui::snapshot;
use ultar_ui::widgets::{Label, Toast, Tone};
use ultar_ui::Size;

/// The message, its button, and whether a phone shows it too.
const FIXED: [(&str, Option<&str>, bool); 10] = [
    ("images.cut.done", Some("images.undo"), true),
    ("images.black.done", Some("images.undo"), true),
    ("images.save.failed", None, true),
    ("images.pick_failed", None, true),
    ("images.show.none", None, true),
    ("images.text.copied", None, true),
    ("print.sent", None, true),
    ("print.wait", None, true),
    // (there is no desktop to give a background to on a phone)
    ("images.wallpaper.done", None, false),
    ("images.wallpaper.failed", None, false),
];

/// What of the toast was shortened, as it is drawn on `size`.
fn shortened(lang: Lang, size: Size, message: Label, button: Option<&str>) -> Vec<String> {
    let mut ui = ui(lang, size);
    let toast = Toast::new(1, Tone::Info, message);
    let toast = match button {
        Some(button) => toast.action(Label::key(button)),
        None => toast,
    };
    ui.show_toast(toast).unwrap();
    let (_, seen) = audit::record(|| snapshot::render(&mut ui).unwrap());
    assert!(!seen.texts.is_empty(), "nothing is drawn");
    let cut = seen.texts.into_iter().filter(|t| t.truncated);
    cut.map(|t| t.text).collect()
}

#[test]
fn every_short_message_fits_its_toast() {
    let mut wrong = Vec::new();
    for lang in [Lang::De, Lang::En, Lang::Ar] {
        for (key, button, phone) in FIXED {
            for size in [WIDE, PHONE] {
                if size == PHONE && !phone {
                    continue;
                }
                for text in shortened(lang, size, Label::key(key), button) {
                    wrong.push(format!("{lang:?} {} {key}: {text}", size.w));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "shortened:\n{}", wrong.join("\n"));
}

/// A message with a file's name in it may be shortened, but only in the name: what happened
/// stands before it.
#[test]
fn a_long_name_takes_nothing_from_what_is_said() {
    let long = "Ferien an der See mit allen Kindern und dem Hund (bearbeitet).png";
    for lang in [Lang::De, Lang::En, Lang::Ar] {
        for key in ["images.saving", "images.save.done"] {
            let said = |name: &str| Label::key_with(key, &[("name", name)]);
            let tr = ultar_images::i18n::translator(lang);
            let words = said("").resolve(&tr).replace(['\u{2068}', '\u{2069}'], "");
            let cut = shortened(lang, PHONE, said(long), None);
            let shown = cut.first().expect("the name is too long for a phone");
            let shown = shown.replace(['\u{2068}', '\u{2069}'], "");
            assert!(shown.starts_with(words.trim()), "{lang:?} {key}: {shown}");
        }
    }
}
