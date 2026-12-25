//! The separated areas, "Show all data", the shares and a paired device as a place (boards
//! ExplorerStart, ExplorerDevice; OFFEN-PLAN 9.5, 9.6c): `files.area`, `files.area.all`,
//! `files.shared`, `files.peer`, clicked like a person would, against the broker's and the
//! mesh's fakes.
mod common;

use common::*;
use ultar_bus::messages::mesh::DeviceKind;
use ultar_files::action::{Command, Target};
use ultar_files::fs::{AreaId, Loc};
use ultar_files::outer::{SHARE_APP, SHARE_DEVICE};
use ultar_files::overview::Page;
use ultar_files::service::places::{Area, AreaKind, ItemKind, Listed};
use ultar_files::service::Device;
use ultar_files::{App, Mode};
use ultar_i18n::Lang;
use ultar_ui::event::ActionKind;
use ultar_ui::widgets::Label;

const APP: &str = "foreign.deb-mousepad";

fn world() -> (Root, Places) {
    let r = Root::new();
    r.write("appdata/foreign.deb-mousepad/Dokumente/notiz.txt", b"hallo");
    r.write("appdata/foreign.deb-mousepad/.config/geheim", b"token");
    std::fs::create_dir_all(r.path("documents/Verträge")).unwrap();
    r.write("documents/Verträge/a.pdf", b"pdf");
    let places = Places::default();
    {
        let mut p = places.borrow_mut();
        p.root = r.path("appdata");
        p.areas = vec![Area {
            app: APP.into(),
            kind: AreaKind::Linux,
        }];
        p.unlock_answer = 600;
    }
    (r, places)
}

fn wide(
    r: &Root,
    places: &Places,
) -> (
    App,
    std::rc::Rc<std::cell::RefCell<ultar_files::service::Fake>>,
) {
    let (mut app, fake) = app_with(
        r,
        Mode::Window,
        Lang::En,
        Some("files://documents/"),
        places,
    );
    app.ui.set_size(ultar_ui::Size::new(1440.0, 860.0)).unwrap();
    app.rebuild().unwrap();
    app.ui.layout();
    (app, fake)
}

fn press(app: &mut App, target: Target) {
    let n = node(app, &target);
    click(app, n);
}

fn open(app: &mut App, name: &str) {
    let n = node(app, &Target::Item(name.into()));
    double_click(app, n);
}

fn names(app: &App) -> Vec<String> {
    let mut n: Vec<String> = app
        .state
        .items
        .iter()
        .map(|i| i.entry.name.clone())
        .collect();
    n.sort();
    n
}

fn menu(app: &mut App, id: u32) {
    let items = app.built().items.unwrap();
    act(app, items, ActionKind::MenuChosen(id));
}

#[test]
fn files_area_shows_the_files_of_the_app_and_copies_them_out() {
    let (r, places) = world();
    let (mut app, fake) = wide(&r, &places);
    press(&mut app, Target::DevicePage);
    assert_eq!(app.state.sides.over.page, Page::Device);
    // the area's tile on "This device" and its row in the sidebar are both files.area
    press(&mut app, Target::Area(0));
    assert_eq!(app.state.folder, Loc::root(AreaId::Separate(APP.into())));
    assert_eq!(names(&app), ["Dokumente"], "no hidden data by default");
    open(&mut app, "Dokumente");
    assert_eq!(names(&app), ["notiz.txt"]);
    // read-only: nothing is moved to the trash or renamed there
    app.state.selected = vec!["notiz.txt".into()];
    menu(&mut app, Command::Trash.id());
    assert!(exists(
        &r.path("appdata/foreign.deb-mousepad/Dokumente/notiz.txt")
    ));
    // opened: a copy in the downloads, opened with its app
    open(&mut app, "notiz.txt");
    assert_eq!(
        std::fs::read(r.path("downloads/notiz.txt")).unwrap(),
        b"hallo"
    );
    assert_eq!(fake.borrow().opened.len(), 1);
    // Copy here, Paste in the documents: copied out, the original stays
    app.state.selected = vec!["notiz.txt".into()];
    menu(&mut app, Command::Copy.id());
    press(&mut app, Target::Place(1));
    assert_eq!(app.state.folder, Loc::root(AreaId::Documents));
    menu(&mut app, Command::Paste.id());
    assert_eq!(
        std::fs::read(r.path("documents/notiz.txt")).unwrap(),
        b"hallo"
    );
    assert!(exists(
        &r.path("appdata/foreign.deb-mousepad/Dokumente/notiz.txt")
    ));
    assert_eq!(
        app.state.notice.as_ref().map(|n| n.key),
        Some("files.notice.imported")
    );
}

#[test]
fn files_area_all_shows_all_data_only_after_the_administrator() {
    let (r, places) = world();
    let (mut app, _) = wide(&r, &places);
    press(&mut app, Target::DevicePage);
    let switch = node(&app, &Target::AllData);
    act(&mut app, switch, ActionKind::Toggled(true));
    app.poll().unwrap();
    assert!(app.state.outside.outer.all);
    press(&mut app, Target::Area(0));
    assert_eq!(names(&app), [".config", "Dokumente"]);
    // off again: hidden data is gone
    press(&mut app, Target::DevicePage);
    let switch = node(&app, &Target::AllData);
    act(&mut app, switch, ActionKind::Toggled(false));
    assert!(!places.borrow().all_open);
    press(&mut app, Target::Area(0));
    assert_eq!(names(&app), ["Dokumente"]);
    // refused in the system dialog: stays off, and says so
    places.borrow_mut().unlock_answer = 0;
    press(&mut app, Target::DevicePage);
    let switch = node(&app, &Target::AllData);
    act(&mut app, switch, ActionKind::Toggled(true));
    app.poll().unwrap();
    assert!(!app.state.outside.outer.all);
    assert_eq!(
        app.state.notice.as_ref().map(|n| n.key),
        Some("files.notice.all_refused")
    );
}

#[test]
fn files_shared_lists_the_shares_and_ends_one() {
    let (r, places) = world();
    let (mut app, fake) = wide(&r, &places);
    fake.borrow_mut().mesh.devices = vec![Device {
        id: "km1".into(),
        name: "KM One".into(),
        kind: DeviceKind::Phone,
        reachable: true,
    }];
    app.poll().unwrap();
    app.state.selected = vec!["Verträge".into()];
    menu(&mut app, SHARE_APP);
    app.state.selected = vec!["Verträge".into()];
    menu(&mut app, SHARE_DEVICE);
    app.poll().unwrap();
    let shares = places.borrow().shares.clone();
    assert_eq!(shares.len(), 2);
    assert_eq!(shares[0].target, format!("app:{APP}"));
    assert_eq!(shares[1].target, "mesh:km1");
    assert!(shares[0].place.starts_with("files://documents/"));
    press(&mut app, Target::SharedPage);
    assert_eq!(app.state.sides.over.page, Page::Shared);
    assert_eq!(app.state.outside.outer.shares.len(), 2);
    press(&mut app, Target::Unshare(0));
    assert_eq!(places.borrow().shares.len(), 1);
    // a share shows its item
    press(&mut app, Target::Share(0));
    assert_eq!(app.state.sides.over.page, Page::Folder);
    assert_eq!(app.state.folder, loc(AreaId::Documents, &["Verträge"]));
}

#[test]
fn files_peer_shows_what_a_paired_device_shares_and_fetches_a_file() {
    let (r, places) = world();
    let item = |name: &str, kind| Listed {
        name: name.into(),
        kind,
        size: 3,
        modified: 0,
    };
    places.borrow_mut().peers = vec![
        ("km1".into(), vec![], vec![item("Fotos", ItemKind::Folder)]),
        (
            "km1".into(),
            vec!["Fotos".into()],
            vec![item("a.png", ItemKind::File)],
        ),
    ];
    let (mut app, fake) = wide(&r, &places);
    fake.borrow_mut().mesh.devices = vec![
        Device {
            id: "km1".into(),
            name: "KM One".into(),
            kind: DeviceKind::Phone,
            reachable: true,
        },
        Device {
            id: "away".into(),
            name: "Laptop".into(),
            kind: DeviceKind::Phone,
            reachable: false,
        },
    ];
    app.poll().unwrap();
    press(&mut app, Target::PeerPlace(0));
    assert_eq!(app.state.folder, Loc::root(AreaId::Peer("km1".into())));
    assert_eq!(names(&app), ["Fotos"]);
    open(&mut app, "Fotos");
    assert_eq!(names(&app), ["a.png"]);
    open(&mut app, "a.png");
    assert_eq!(
        places.borrow().fetched,
        [(
            "km1".to_owned(),
            vec!["Fotos".to_owned(), "a.png".to_owned()]
        )]
    );
    // a device that is not connected: greyed out, nothing happens
    let before = app.state.folder.clone();
    press(&mut app, Target::PeerPlace(1));
    assert_eq!(app.state.folder, before);
}

/// A paired device has its name and the icon of what it is wherever Files names it, and while it
/// shares nothing, its place says how that is done. Two installed computers showed a telephone,
/// "Paired device" as the title and "This folder is empty" (25.12.2026).
#[test]
fn a_paired_computer_is_shown_as_what_it_is() {
    let (r, places) = world();
    places.borrow_mut().peers = vec![("nb".into(), vec![], vec![])];
    let (mut app, fake) = wide(&r, &places);
    fake.borrow_mut().mesh.devices = vec![Device {
        id: "nb".into(),
        name: "Laptop".into(),
        kind: DeviceKind::Desktop,
        reachable: true,
    }];
    app.poll().unwrap();
    app.state.selected = vec!["Verträge".into()];
    let menu = ultar_files::view::item_menu(&app.state);
    let subs = menu.items.iter().filter_map(|i| i.submenu.as_ref());
    let icons: Vec<_> = subs
        .flat_map(|m| &m.items)
        .filter(|i| i.label == Label::data("Laptop"))
        .map(|i| i.icon)
        .collect();
    let computer = Some(ultar_ui::icon::IconId::Device);
    assert_eq!(icons, [computer, computer], "Send to, Share with");
    press(&mut app, Target::PeerPlace(0));
    let tr = app.ui.translator().clone();
    let said: Vec<String> = (app.ui.a11y_tree().iter())
        .filter_map(|n| n.name.as_ref())
        .map(|l| l.resolve(&tr).replace(['\u{2068}', '\u{2069}'], ""))
        .collect();
    let has = |text: &str| said.iter().any(|s| s == text);
    assert!(has("Laptop shares nothing here yet"), "{said:?}");
    assert!(!has("Paired device") && !has("This folder is empty"));
}
