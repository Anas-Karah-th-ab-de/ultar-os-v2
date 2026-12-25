//! A PDF whose name holds what nobody sees: a mark of direction, a blank without a width, a
//! control character. The reader shows them in its title and in the list of what was open last,
//! and an Arabic name stays as it is.

mod common;

use common::*;
use ultar_i18n::Lang;
use ultar_ui::tokens::ThemeKind;

#[test]
fn a_file_name_hides_nothing() {
    let strange = "Brief\u{202E}txt\u{200B}\u{7}.pdf";
    let seen = "Brief\u{FFFD}txt\u{FFFD}\u{FFFD}.pdf";
    let plain = "رسالة أنس.pdf";
    for (name, seen) in [(strange, seen), (plain, plain)] {
        let a = areas("names", &["plain3.pdf"]);
        let documents = a.join("documents");
        std::fs::rename(documents.join("plain3.pdf"), documents.join(name)).unwrap();
        let address = name.bytes().map(|b| format!("%{b:02X}"));
        let uri = format!("files://documents/{}", address.collect::<String>());
        let mut app = reader(Some(&uri), &a, Lang::Ar, ThemeKind::Dark, WIDE);
        open_and_show(&mut app);
        ctrl(&mut app, 'o');
        let tree = app.ui.a11y_tree();
        let said = tree.iter().map(|n| n.describe(app.ui.translator()));
        for text in [said.collect::<Vec<_>>().join("\n"), app.title()] {
            let hidden = text.find(['\u{202E}', '\u{200B}', '\u{7}']);
            assert!(hidden.is_none() && text.contains(seen), "{text:?}");
        }
    }
}
