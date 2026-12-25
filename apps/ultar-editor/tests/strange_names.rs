//! A file whose name holds what nobody sees: a mark of direction, a blank without a width, a
//! control character. The window shows them wherever the name stands – in its title, in a question
//! and in what it says after a save –, and an Arabic name stays as it is.

mod common;

use common::*;
use ultar_ui::event::Key;

#[test]
fn a_file_name_hides_nothing() {
    let strange = "Brief\u{202E}fdp\u{200B}\u{7}.txt";
    let seen = "Brief\u{FFFD}fdp\u{FFFD}\u{FFFD}.txt";
    let plain = "رسالة أنس.txt";
    for (tag, name, seen) in [("strange", strange, seen), ("plain", plain, plain)] {
        let a = areas(tag);
        let file = a.join("documents").join(name);
        std::fs::write(&file, "eins\n").unwrap();
        let address = name.bytes().map(|b| format!("%{b:02X}"));
        let uri = format!("files://documents/{}", address.collect::<String>());
        let mut e = editor(Some(&uri), &a);
        let named = |text: String, place: &str| {
            let hidden = text.find(['\u{202E}', '\u{200B}', '\u{7}']);
            assert!(hidden.is_none() && text.contains(seen), "{place}: {text:?}");
        };
        named(e.title(), "title");
        type_text(&mut e, "x");
        write_from_outside(&file, "zwei\n");
        key(&mut e, Key::Char('s'), true);
        assert!(asking(&e));
        named(shown(&mut e), "question");
        click(&mut e, "editor.outside.overwrite");
        named(shown(&mut e), "saved");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "xeins\n");
    }
}
