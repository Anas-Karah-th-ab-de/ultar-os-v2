//! The boards of the Explorer (OFFEN-PLAN 9.3/9.4): ExplorerStart, ExplorerDevice,
//! ExplorerTwoSides, CompactExplorer – every `files.*` action they add, clicked like a person
//! would, on a real temporary file system.
mod common;

use common::*;
use ultar_files::action::{Command, Target};
use ultar_files::fs::{AreaId, Loc};
use ultar_files::overview::Page;
use ultar_files::start::Start;
use ultar_files::{App, Mode};
use ultar_i18n::Lang;
use ultar_ui::event::ActionKind;
use ultar_ui::widgets::Label;

fn root() -> Root {
    let r = Root::new();
    std::fs::create_dir_all(r.path("documents/مشاريع")).unwrap();
    r.write("documents/مشاريع/تقرير.docx", b"docx");
    r.write("documents/عقد.docx", b"docx");
    r.write("downloads/مخطط.png", b"png");
    r.write("removable/USB/صور/رحلة.png", b"png");
    r
}

/// A window as wide as the boards (1440), so that the toolbar holds the scope and preview.
fn wide(r: &Root, lang: Lang) -> App {
    wide_with(r, lang).0
}

fn wide_with(
    r: &Root,
    lang: Lang,
) -> (
    App,
    std::rc::Rc<std::cell::RefCell<ultar_files::service::Fake>>,
) {
    let (mut app, fake) = app(r, Mode::Window, lang, Some("files://documents/"));
    app.ui.set_size(ultar_ui::Size::new(1440.0, 860.0)).unwrap();
    app.rebuild().unwrap();
    app.ui.layout();
    (app, fake)
}

fn press(app: &mut App, target: Target) {
    let n = node(app, &target);
    click(app, n);
}

#[test]
fn files_start_files_pin_and_files_recent() {
    let r = root();
    let (mut app, fake) = app(&r, Mode::Window, Lang::Ar, Some("files://documents/"));
    // "Pin to Start" on a folder (context menu), then the start page shows it
    app.state.selected = vec!["مشاريع".into()];
    let items = app.built().items.unwrap();
    act(&mut app, items, ActionKind::MenuChosen(Command::Pin.id()));
    assert_eq!(
        app.state.notice.as_ref().map(|n| n.key),
        Some("files.notice.pinned")
    );
    // open a file: it heads "recently used"
    app.state.selected = vec!["عقد.docx".into()];
    let items = app.built().items.unwrap();
    act(&mut app, items, ActionKind::MenuChosen(Command::Open.id()));
    assert_eq!(fake.borrow().opened.len(), 1, "opened with its app");
    press(&mut app, Target::StartPage);
    assert_eq!(app.state.sides.over.page, Page::Start);
    // both survive the window: a new window reads them from the home folder
    let (mut again, fake2) = app_of(&r);
    press(&mut again, Target::StartPage);
    press(&mut again, Target::Recent(0));
    assert_eq!(
        fake2.borrow().opened.len(),
        1,
        "files.recent opens the file with its app"
    );
    // its menu: "Show in folder" shows the file selected in its folder, and opens nothing
    press(&mut again, Target::StartPage);
    let recent = node(&again, &Target::Recent(0));
    let show = ActionKind::MenuChosen(ultar_files::action::SHOW_IN_FOLDER);
    act(&mut again, recent, show);
    assert_eq!(again.state.sides.over.page, Page::Folder);
    assert_eq!(again.state.folder, loc(AreaId::Documents, &[]));
    assert_eq!(again.state.selected, ["عقد.docx"]);
    assert_eq!(fake2.borrow().opened.len(), 1);
    press(&mut again, Target::StartPage);
    press(&mut again, Target::Pin(0));
    assert_eq!(again.state.sides.over.page, Page::Folder);
    assert_eq!(again.state.folder, loc(AreaId::Documents, &["مشاريع"]));
    // back from the start page returns to the folder
    press(&mut again, Target::StartPage);
    press(&mut again, Target::Back);
    assert_eq!(again.state.sides.over.page, Page::Folder);
    // unpinned again: the start page has no pins
    again.state.selected.clear();
    let items = again.built().items.unwrap();
    act(&mut again, items, ActionKind::MenuChosen(Command::Pin.id()));
    assert!(again.state.sides.over.start.pins.is_empty());
}

/// `privacy.file_history` off: what was remembered goes from the home folder too, nothing new
/// comes into the list, the pins stay, and the page says why it is empty.
#[test]
fn without_a_file_history_the_start_page_keeps_only_the_pins() {
    let r = root();
    let kept = "pin\tdocuments:مشاريع\nrecent\t5\tdocuments:عقد.docx\n";
    r.write("home/.ultar-files-start", kept.as_bytes());
    let (mut app, _) = app_of(&r);
    assert_eq!(app.state.sides.over.start.recent.len(), 1);
    app.state.sides.over.start = Start::load_as(&r.fs(), true);
    let text = std::fs::read_to_string(r.path("home/.ultar-files-start")).unwrap();
    assert_eq!(text, "pin\tdocuments:مشاريع\n");
    app.state.selected = vec!["عقد.docx".into()];
    let items = app.built().items.unwrap();
    act(&mut app, items, ActionKind::MenuChosen(Command::Open.id()));
    press(&mut app, Target::StartPage);
    assert!(app.built().node(&Target::Recent(0)).is_none());
    assert!(app.built().node(&Target::Pin(0)).is_some());
    let why = Label::key("files.start.off");
    let said = app
        .ui
        .a11y_tree()
        .into_iter()
        .any(|n| n.name.as_ref() == Some(&why));
    assert!(said, "the page says why it is empty");
    assert_eq!(Start::load_as(&r.fs(), false).recent, []);
}

fn app_of(
    r: &Root,
) -> (
    App,
    std::rc::Rc<std::cell::RefCell<ultar_files::service::Fake>>,
) {
    app(r, Mode::Window, Lang::En, Some("files://documents/"))
}

#[test]
fn files_device_and_files_volume() {
    let r = root();
    let mut app = wide(&r, Lang::En);
    press(&mut app, Target::DevicePage);
    assert_eq!(app.state.sides.over.page, Page::Device);
    // the device's own storage and the drive, each measured
    let roots: Vec<AreaId> = app
        .state
        .sides
        .over
        .storages
        .iter()
        .map(|s| s.root.clone())
        .collect();
    assert_eq!(roots, [AreaId::Home, AreaId::Drive("USB".into())]);
    assert!(app
        .state
        .sides
        .over
        .storages
        .iter()
        .all(|s| s.space.is_some_and(|(t, _)| t > 0)));
    // the drive's tile has "Eject"
    assert!(app.built().node(&Target::Eject(0)).is_some());
    press(&mut app, Target::Volume(1));
    assert_eq!(app.state.folder, Loc::root(AreaId::Drive("USB".into())));
    assert_eq!(app.state.sides.over.page, Page::Folder);
}

#[test]
fn files_scope_searches_everywhere() {
    let r = root();
    let mut app = wide(&r, Lang::Ar);
    let scope = node(&app, &Target::Scope);
    act(&mut app, scope, ActionKind::Selected(1));
    assert!(app.state.sides.over.everywhere);
    let search = app.built().search.unwrap();
    app.ui.set_text(search, "رحلة").unwrap();
    act(&mut app, search, ActionKind::TextChanged);
    assert_eq!(app.state.sides.over.page, Page::Found);
    let hits: Vec<Loc> = app
        .state
        .sides
        .over
        .found
        .iter()
        .map(|f| f.0.clone())
        .collect();
    assert_eq!(
        hits,
        [loc(AreaId::Drive("USB".into()), &["صور", "رحلة.png"])]
    );
    // a hit shows the item in its folder, selected
    press(&mut app, Target::Hit(0));
    assert_eq!(app.state.folder, loc(AreaId::Drive("USB".into()), &["صور"]));
    assert_eq!(app.state.selected, ["رحلة.png"]);
    // "Here" again: the search stays in the folder
    let scope = node(&app, &Target::Scope);
    act(&mut app, scope, ActionKind::Selected(0));
    assert!(!app.state.sides.over.everywhere);
}

#[test]
fn files_preview_and_files_preview_open() {
    let r = root();
    let (mut app, fake) = wide_with(&r, Lang::En);
    assert!(app.built().node(&Target::PreviewOpen).is_none());
    press(&mut app, Target::Preview);
    assert!(app.state.sides.over.preview);
    let file = node(&app, &Target::Item("عقد.docx".into()));
    click(&mut app, file);
    app.rebuild().unwrap();
    assert!(fake.borrow().opened.is_empty());
    press(&mut app, Target::PreviewOpen);
    assert_eq!(
        fake.borrow().opened.len(),
        1,
        "opened with its app: {:?} {:?} {:?}",
        app.state.selected,
        app.state.notice,
        app.state.dialog
    );
    press(&mut app, Target::Preview);
    assert!(!app.state.sides.over.preview);
    assert!(app.built().node(&Target::PreviewOpen).is_none());
}

#[test]
fn files_side_activates_the_other_side() {
    let r = root();
    let mut app = wide(&r, Lang::Ar);
    press(&mut app, Target::DualPane);
    let front = app.state.folder.clone();
    let other = app.state.sides.other.as_ref().unwrap().pane.folder.clone();
    press(&mut app, Target::ActivateSide);
    assert_eq!(app.state.folder, other);
    assert_eq!(app.state.sides.other.as_ref().unwrap().pane.folder, front);
}

#[test]
fn on_a_phone_the_start_page_shows_the_storages_and_recent_files() {
    let r = root();
    let (mut app, _) = app(&r, Mode::Window, Lang::Ar, Some("files://documents/"));
    app.ui.set_size(ultar_ui::Size::new(360.0, 700.0)).unwrap();
    app.rebuild().unwrap();
    // "Places" leads there: after the places, the drive and the trash
    press(&mut app, Target::PlacesMenu);
    app.ui.close_menu();
    let menu = node(&app, &Target::PlacesMenu);
    let start = app.state.places.len() + app.state.drives.len() + 1;
    act(&mut app, menu, ActionKind::MenuChosen(1000 + start as u32));
    assert_eq!(app.state.sides.over.page, Page::Start);
    assert!(app.built().node(&Target::Volume(0)).is_some());
    assert!(app.built().node(&Target::Volume(1)).is_some());
    app.ui.layout();
    for i in 0..2 {
        let rect = app.ui.rect(node(&app, &Target::Volume(i))).unwrap();
        assert!(rect.x >= 0.0 && rect.x + rect.w <= 360.5, "{i}: {rect:?}");
    }
    press(&mut app, Target::Volume(1));
    assert_eq!(app.state.folder, Loc::root(AreaId::Drive("USB".into())));
}

/// In the view with symbols a long name takes a second line; the symbols of a row stay at one
/// height, in both sides of a window as well.
#[test]
fn the_symbols_of_a_row_stand_at_one_height() {
    let r = Root::new();
    r.write("documents/a.txt", b"a");
    r.write("documents/probe-tunnel.conf", b"b");
    let mut app = wide(&r, Lang::De);
    press(&mut app, Target::DualPane);
    app.ui.layout();
    for side in [Target::Item, Target::OtherItem] {
        let at = |name: &str| app.ui.rect(node(&app, &side(name.into())));
        let (short, long) = (at("a.txt").unwrap(), at("probe-tunnel.conf").unwrap());
        assert!(long.x > short.x, "{short:?} {long:?}");
        assert_eq!(short.y, long.y, "one row");
        assert!(long.h > short.h + 10.0, "two lines: {short:?} {long:?}");
    }
}

/// The gate `tools/vm/vmware_input_gate.py` clicks the search field by its place (`files_field`,
/// `files_search`, `files_wide`): whoever moves the field here moves it there too.
#[test]
fn the_search_field_stands_where_the_input_gate_clicks() {
    let r = root();
    for (width, moved) in [
        (768.0, 0.0),
        (1024.0, 0.0),
        (1152.0, 167.0),
        (1280.0, 167.0),
    ] {
        let (mut app, _) = app(&r, Mode::Window, Lang::Ar, Some("files://documents/"));
        app.ui.set_size(ultar_ui::Size::new(width, 700.0)).unwrap();
        app.rebuild().unwrap();
        app.ui.layout();
        let field = app.ui.rect(app.built().search.unwrap()).unwrap();
        let click = 160.0 + moved;
        assert!(
            field.x < click && click < field.x + field.w,
            "{width}: {field:?}"
        );
        assert!((field.x - 132.0 - moved).abs() <= 2.0, "{width}: {field:?}");
    }
}
