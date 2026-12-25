//! A picture whose name holds what nobody sees: a mark of direction, a blank without a width. The
//! window shows them above the picture and in its question, and an Arabic name stays as it is.
//! (A control character is no part of an address, `ultar-place`: such a picture is not opened.)
#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use ultar_i18n::Lang;
use ultar_images::app::ImagesApp;
use ultar_ui::event::{ActionKind, Key};

#[test]
fn a_file_name_hides_nothing() {
    let strange = "Bild\u{202E}exe\u{200B}.png";
    let seen = "Bild\u{FFFD}exe\u{FFFD}.png";
    let plain = "صورة أنس.png";
    for (name, seen) in [(strange, seen), (plain, plain)] {
        let root = Root::new();
        root.picture(&format!("media-pictures/{name}"), 40, 20, [200, 30, 30]);
        let address = name.bytes().map(|b| format!("%{b:02X}"));
        let uri = format!("files://media-pictures/{}", address.collect::<String>());
        let mut app = window(&root, Some(&uri), Lang::Ar, WIDE);
        let named = |app: &mut ImagesApp, place: &str| {
            let tree = app.ui.a11y_tree();
            let said = tree.iter().map(|n| n.describe(app.ui.translator()));
            let text = said.collect::<Vec<_>>().join("\n");
            let hidden = text.find(['\u{202E}', '\u{200B}']);
            assert!(hidden.is_none() && text.contains(seen), "{place}: {text:?}");
        };
        named(&mut app, "bar");
        // cut to a square: closing the window asks first
        key(&mut app, Key::Char('c'));
        let ratios = app.cut_ratios().unwrap();
        act(&mut app, ratios, ActionKind::Selected(2));
        key(&mut app, Key::Enter);
        assert!(!app.may_close().unwrap() && app.asks());
        named(&mut app, "question");
    }
}
