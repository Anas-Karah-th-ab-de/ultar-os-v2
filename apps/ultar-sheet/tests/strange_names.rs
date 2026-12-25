//! A workbook whose name holds what nobody sees: a mark of direction, a blank without a width, a
//! control character. The window shows them wherever the name stands – in its title, in a question
//! and in what it says after a save –, and an Arabic name stays as it is.

mod common;

use common::*;
use ultar_i18n::Lang;
use ultar_sheet::app::SheetApp;
use ultar_sheet::file::{self, Format};
use ultar_ui::tokens::ThemeKind;

#[test]
fn a_file_name_hides_nothing() {
    let strange = "Liste\u{202E}fdp\u{200B}\u{7}.xlsx";
    let seen = "Liste\u{FFFD}fdp\u{FFFD}\u{FFFD}.xlsx";
    let plain = "قائمة أنس.xlsx";
    for (tag, name, seen) in [("strange", strange, seen), ("plain", plain, plain)] {
        let d = dirs(tag);
        let path = d.areas.join("documents").join(name);
        let written = || file::save(&path, &sample(false).wb, Format::Xlsx, 0).unwrap();
        written();
        let mut a = app(&d, Lang::Ar, ThemeKind::Dark, WIDE);
        a.loaded(path.clone(), file::open(&path)).unwrap();
        let named = |a: &mut SheetApp, place: &str| {
            let tree = a.ui.a11y_tree();
            let said = tree.iter().map(|n| n.describe(a.ui.translator()));
            let text = said.collect::<Vec<_>>().join("\n");
            for text in [text, a.title()] {
                let hidden = text.find(['\u{202E}', '\u{200B}', '\u{7}']);
                assert!(hidden.is_none() && text.contains(seen), "{place}: {text:?}");
            }
        };
        put(&mut a, 0, 0, "x");
        written();
        ctrl(&mut a, 's');
        assert!(a.question().is_some());
        named(&mut a, "question");
        let [_, _, overwrite, _] = a.dialog_nodes();
        click(&mut a, overwrite.unwrap());
        assert!(a.question().is_none() && !a.core.book.dirty());
        named(&mut a, "saved");
    }
}
