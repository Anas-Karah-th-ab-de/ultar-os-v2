//! "Show in folder" of another app (`ultar-files --select FILE`, `files://…?action=show` from
//! the launcher): the folder is shown with the file selected and in view, nothing else happens.

mod common;

use common::*;
use ultar_files::action::Target;
use ultar_files::uri::show;
use ultar_files::Mode;
use ultar_i18n::Lang;

/// The address the program makes of the path another app sees.
fn address(file: &str) -> String {
    show(file, std::path::Path::new("/areas")).unwrap()
}

#[test]
fn the_file_is_selected_in_its_folder_and_in_view() {
    let root = Root::new();
    for i in 0..400 {
        root.write(&format!("downloads/web/file {i:03}.txt"), b"x");
    }
    let uri = address("/areas/downloads/web/file 390.txt");
    let (mut app, fake) = app(&root, Mode::Window, Lang::Ar, Some(&uri));
    assert_eq!(app.state.folder.parts, ["web"]);
    assert_eq!(app.state.selected, ["file 390.txt"]);
    assert!(app.state.dialog.is_none() && fake.borrow().opened.is_empty());
    let size = app.ui.size();
    let inside = |app: &mut ultar_files::App, name: &str| {
        app.ui.layout();
        let tile = node(app, &Target::Item(name.into()));
        let r = app.ui.rect(tile).unwrap();
        r.y >= 0.0 && r.y + r.h <= size.h
    };
    assert!(inside(&mut app, "file 390.txt"), "scrolled into view");
    // counter-check: the top of the folder is out of view now
    assert!(!inside(&mut app, "file 000.txt"));
    // and it stays there when the window is built again
    app.rebuild().unwrap();
    assert!(inside(&mut app, "file 390.txt"));
}

#[test]
fn a_file_that_is_gone_is_said_and_its_folder_shown() {
    let root = Root::new();
    root.write("downloads/a.txt", b"a");
    let uri = address("files://downloads/weg.pdf");
    let (app, _) = app(&root, Mode::Window, Lang::De, Some(&uri));
    assert!(app.state.folder.parts.is_empty() && app.state.selected.is_empty());
    let notice = app.state.notice.clone().unwrap();
    assert_eq!(
        (notice.key, notice.name.as_str()),
        ("files.notice.gone", "weg.pdf")
    );
}
