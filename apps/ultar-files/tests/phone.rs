//! Files on a phone (board CompactExplorer) and on the pages that are no folder: everything of
//! the toolbar is inside the window, the search has a row of its own, "More" holds what the
//! folder offers, one tap opens; on a page the search looks everywhere and nothing happens in
//! the folder behind it.
mod common;

use common::*;
use ultar_files::action::{Command, Target};
use ultar_files::fs::{AreaId, Loc};
use ultar_files::model::ViewMode;
use ultar_files::overview::Page;
use ultar_files::{App, Mode};
use ultar_i18n::Lang;
use ultar_ui::event::{ActionKind, Key};
use ultar_ui::snapshot::{render, write_atomic, Image};
use ultar_ui::tokens::InputMode;
use ultar_ui::Size;

const PHONE: Size = Size::new(360.0, 720.0);

fn world() -> Root {
    let r = Root::new();
    r.write("documents/Verträge/Miete.pdf", b"pdf");
    r.write("documents/Brief.txt", b"hallo");
    r.write("downloads/Mietspiegel.txt", b"x");
    r
}

fn start(r: &Root, lang: Lang, size: Size, touch: bool) -> App {
    let (mut app, _) = app(r, Mode::Window, lang, Some("files://documents/"));
    if touch {
        app.ui.set_input_mode(InputMode::Touch);
    }
    app.ui.set_size(size).unwrap();
    app.rebuild().unwrap();
    app.ui.layout();
    app
}

fn press(app: &mut App, target: Target) {
    let n = node(app, &target);
    click(app, n);
}

/// Writes `text` into the search field.
fn search(app: &mut App, text: &str) {
    let field = node(app, &Target::Search);
    app.ui.set_text(field, text).unwrap();
    act(app, field, ActionKind::TextChanged);
}

fn shown(app: &App, name: &str) -> bool {
    app.built().node(&Target::Item(name.into())).is_some()
}

#[test]
fn the_toolbar_of_a_phone_fits_and_the_search_has_a_row() {
    for lang in [Lang::De, Lang::En, Lang::Ar] {
        for touch in [false, true] {
            let r = world();
            let mut app = start(&r, lang, PHONE, touch);
            let bar = [
                Target::Back,
                Target::PlacesMenu,
                Target::SearchOpen,
                Target::More,
            ];
            let mut edges = Vec::new();
            for target in &bar {
                let rect = app.ui.rect(node(&app, target)).unwrap();
                assert!(
                    rect.x >= 0.0 && rect.x + rect.w <= PHONE.w,
                    "{lang:?} {target:?}"
                );
                edges.push((rect.x, rect.x + rect.w));
            }
            edges.sort_by(|a, b| a.0.total_cmp(&b.0));
            assert!(
                edges.windows(2).all(|p| p[0].1 <= p[1].0),
                "{lang:?} {edges:?}"
            );
            assert!(app.built().node(&Target::Search).is_none());
            press(&mut app, Target::SearchOpen);
            let field = node(&app, &Target::Search);
            assert_eq!(app.ui.focused(), Some(field), "the person can type at once");
            assert!(app.ui.rect(field).unwrap().w > 300.0);
            search(&mut app, "brief");
            assert!(shown(&app, "Brief.txt") && !shown(&app, "Verträge"));
            press(&mut app, Target::SearchOpen);
            assert!(app.built().node(&Target::Search).is_none());
            assert!(shown(&app, "Verträge"), "put away, the search is over");
        }
    }
}

#[test]
fn more_holds_what_the_folder_offers_and_one_tap_opens() {
    let r = world();
    let mut app = start(&r, Lang::De, PHONE, true);
    let more = node(&app, &Target::More);
    click(&mut app, more);
    assert_eq!(app.ui.menu_owner(), Some(more));
    app.ui.close_menu();
    act(&mut app, more, ActionKind::MenuChosen(Command::List.id()));
    assert_eq!(app.state.look.view, ViewMode::List);
    let more = node(&app, &Target::More);
    act(&mut app, more, ActionKind::MenuChosen(Command::List.id()));
    assert_eq!(app.state.look.view, ViewMode::Grid);
    let more = node(&app, &Target::More);
    act(
        &mut app,
        more,
        ActionKind::MenuChosen(Command::NewFolder.id()),
    );
    let made = std::fs::read_dir(r.path("documents")).unwrap().count();
    assert_eq!(made, 3, "a new folder");
    app.state.dialog = None;
    app.rebuild().unwrap();
    app.ui.layout();
    press(&mut app, Target::Item("Verträge".into()));
    assert_eq!(app.state.folder, loc(AreaId::Documents, &["Verträge"]));
    // with a mouse one click marks
    let mut app = start(&r, Lang::De, PHONE, false);
    press(&mut app, Target::Item("Verträge".into()));
    assert_eq!(app.state.folder, Loc::root(AreaId::Documents));
    assert_eq!(app.state.selected, ["Verträge"]);
}

#[test]
fn on_a_page_the_search_looks_everywhere_and_the_folder_behind_stays() {
    let r = world();
    for size in [Size::new(1280.0, 800.0), PHONE] {
        let mut app = start(&r, Lang::De, size, false);
        app.state.sides.over.page = Page::Start;
        app.reload();
        app.rebuild().unwrap();
        app.ui.layout();
        if size == PHONE {
            press(&mut app, Target::SearchOpen);
            assert!(
                app.built().node(&Target::More).is_none(),
                "no folder, nothing more"
            );
        } else {
            let off = |t: Target| app.ui.is_disabled(node(&app, &t));
            assert!(off(Target::NewFolder) && off(Target::ViewMode) && off(Target::DualPane));
        }
        search(&mut app, "miet");
        assert_eq!(app.state.sides.over.page, Page::Found);
        let found = &app.state.sides.over.found;
        let mut found: Vec<&str> = found.iter().filter_map(|(l, _)| l.name()).collect();
        found.sort_unstable();
        assert_eq!(found, ["Miete.pdf", "Mietspiegel.txt"]);
        // without a text the page is there again, not the folder behind it
        search(&mut app, "");
        assert_eq!(app.state.sides.over.page, Page::Start);
        // the shortcuts of a folder do nothing here
        let before = std::fs::read_dir(r.path("documents")).unwrap().count();
        let mut held = ctrl();
        key(&mut app, Key::Char('v'), held);
        held.shift = true;
        key(&mut app, Key::Char('n'), held);
        assert_eq!(
            std::fs::read_dir(r.path("documents")).unwrap().count(),
            before
        );
        assert!(app.state.dialog.is_none());
    }
}

#[test]
fn the_pages_of_a_phone_are_painted() {
    let to = std::env::var_os("ULTAR_FILES_SHOTS").map(std::path::PathBuf::from);
    for lang in [Lang::De, Lang::Ar] {
        let r = world();
        let mut app = start(&r, lang, PHONE, true);
        let (start, device) = (("Start", Page::Start), ("Device", Page::Device));
        for (name, page) in [("Folder", Page::Folder), start, device] {
            app.state.sides.over.page = page;
            app.reload();
            app.rebuild().unwrap();
            let picture = Image::from_canvas(&render(&mut app.ui).unwrap());
            // "Eject" and the name of a storage are inside its tile, the tiles inside the window
            for (id, target) in app.built().targets.clone() {
                if matches!(target, Target::Volume(_) | Target::Eject(_)) {
                    let rect = app.ui.rect(id).unwrap();
                    assert!(rect.x >= 0.0 && rect.x + rect.w <= PHONE.w, "{target:?}");
                }
            }
            if let Some(dir) = &to {
                std::fs::create_dir_all(dir).unwrap();
                let file = dir.join(format!("CompactFiles{name}-{}.png", lang.code()));
                write_atomic(&file, &picture.encode_png().unwrap()).unwrap();
            }
        }
    }
}
