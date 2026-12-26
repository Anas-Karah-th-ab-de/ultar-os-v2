//! "Shared folders" and "Share with ▸" (OFFEN-PLAN 9.3): who has what and since when, copied
//! anew, ended on the page and in the menu, and the phone's way to every place. With
//! `ULTAR_FILES_SHOTS=<dir>` the pictures are written there.
mod common;

use common::*;
use ultar_bus::messages::mesh::DeviceKind;
use ultar_files::action::{Command, Target};
use ultar_files::fs::{AreaId, Loc};
use ultar_files::outer::{SHARE_APP, SHARE_DEVICE, SHARE_PAGE};
use ultar_files::overview::Page;
use ultar_files::service::places::{Area, AreaKind};
use ultar_files::service::{Device, Share};
use ultar_files::{App, Mode};
use ultar_i18n::Lang;
use ultar_ui::event::{ActionKind, Key, Modifiers, PointerButton};
use ultar_ui::snapshot::{render, write_atomic, Image};
use ultar_ui::ui::NodeId;
use ultar_ui::widgets::MenuItem;
use ultar_ui::Size;

const APP: &str = "foreign.deb-mousepad";
/// 24.12.2026.
const DAY: i64 = 1_798_104_600;
const WIDE: Size = Size::new(1280.0, 800.0);
const PHONE: Size = Size::new(390.0, 844.0);

fn world() -> (Root, Places) {
    let r = Root::new();
    r.write("appdata/foreign.deb-mousepad/notiz.txt", b"hallo");
    r.write("documents/Verträge/Miete.pdf", b"pdf");
    r.write("documents/Budget 2027.xlsx", b"x");
    let places = Places::default();
    {
        let mut p = places.borrow_mut();
        p.root = r.path("appdata");
        p.now = DAY;
        p.areas = vec![Area {
            app: APP.into(),
            kind: AreaKind::Linux,
        }];
    }
    (r, places)
}

fn start(r: &Root, places: &Places, lang: Lang, size: Size) -> App {
    let (mut app, fake) = app_with(r, Mode::Window, lang, Some("files://documents/"), places);
    let device = |id: &str, name: &str, reachable| Device {
        id: id.into(),
        name: name.into(),
        kind: DeviceKind::Phone,
        reachable,
    };
    let (phone, laptop) = (device("km1", "KM One", true), device("nb", "Laptop", false));
    fake.borrow_mut().mesh.devices = vec![phone, laptop];
    app.poll().unwrap();
    app.ui.set_size(size).unwrap();
    app.rebuild().unwrap();
    app.ui.layout();
    app
}

fn press(app: &mut App, target: Target) {
    let n = node(app, &target);
    click(app, n);
}

/// Chooses `id` in the menu of `name`.
fn choose(app: &mut App, name: &str, id: u32) {
    app.state.selected = vec![name.into()];
    let items = app.built().items.unwrap();
    act(app, items, ActionKind::MenuChosen(id));
    app.poll().unwrap();
    app.ui.layout();
}

/// The entries of "Share with ▸" for `name`.
fn share_with(app: &mut App, name: &str) -> Vec<MenuItem> {
    app.state.selected = vec![name.into()];
    let menu = ultar_files::view::item_menu(&app.state);
    let entry = (menu.items.into_iter()).find(|i| i.id == Command::ShareWith.id());
    entry
        .and_then(|e| e.submenu)
        .map_or_else(Vec::new, |m| m.items)
}

fn ticks(app: &mut App, name: &str) -> Vec<(u32, bool)> {
    let items = share_with(app, name).into_iter();
    items.map(|i| (i.id, i.checked == Some(true))).collect()
}

fn notice(app: &App) -> Option<&'static str> {
    app.state.notice.as_ref().map(|n| n.key)
}

/// The second line of a row.
fn said(app: &App, target: &Target) -> String {
    let node = app.ui.a11y_node(node(app, target)).unwrap();
    let text = node.value.or(node.description).unwrap();
    let text = text.resolve(app.ui.translator()).into_owned();
    text.replace(['\u{2068}', '\u{2069}'], "")
}

#[test]
fn share_with_ticks_who_has_the_item_and_ends_it_there() {
    let (r, places) = world();
    let mut app = start(&r, &places, Lang::De, WIDE);
    let (to_app, to_phone, to_laptop) = (SHARE_APP, SHARE_DEVICE, SHARE_DEVICE + 1);
    let nobody = [(to_app, false), (to_phone, false), (to_laptop, false)];
    assert_eq!(ticks(&mut app, "Verträge"), nobody);
    choose(&mut app, "Verträge", to_app);
    assert_eq!(notice(&app), Some("files.notice.shared"));
    let one = [
        (to_app, true),
        (to_phone, false),
        (to_laptop, false),
        (SHARE_PAGE, false),
    ];
    assert_eq!(ticks(&mut app, "Verträge"), one);
    // the other item is shared with nobody
    assert!(ticks(&mut app, "Budget 2027.xlsx")
        .iter()
        .all(|(_, on)| !on));
    // chosen again: the share ends, it is not made twice
    choose(&mut app, "Verträge", to_app);
    assert_eq!(notice(&app), Some("files.notice.unshared"));
    assert!(places.borrow().shares.is_empty());
    assert_eq!(ticks(&mut app, "Verträge"), nobody);
    // a window opened later ticks what is shared already
    choose(&mut app, "Budget 2027.xlsx", to_laptop);
    let mut later = start(&r, &places, Lang::De, WIDE);
    assert!(ticks(&mut later, "Budget 2027.xlsx").contains(&(to_laptop, true)));
    // the way to all shares
    choose(&mut later, "Budget 2027.xlsx", SHARE_PAGE);
    assert_eq!(later.state.sides.over.page, Page::Shared);
}

/// The nodes of `target`, the first from the start of the window first.
fn nodes_of(app: &App, target: &Target) -> Vec<NodeId> {
    let all = app.built().targets.iter().filter(|(_, t)| *t == target);
    let mut nodes: Vec<_> = all.map(|(n, _)| *n).collect();
    let x = |node: &NodeId| app.ui.rect(*node).unwrap().x;
    nodes.sort_by(|a, b| x(a).total_cmp(&x(b)));
    nodes
}

#[test]
fn the_page_says_who_has_what_copies_anew_and_ends_it() {
    let (r, places) = world();
    let mut app = start(&r, &places, Lang::De, WIDE);
    choose(&mut app, "Verträge", SHARE_APP);
    choose(&mut app, "Verträge", SHARE_DEVICE);
    press(&mut app, Target::SharedPage);
    assert_eq!(
        said(&app, &Target::Share(0)),
        "mousepad · Dokumente · seit 24.12.2026"
    );
    assert_eq!(
        said(&app, &Target::Share(1)),
        "KM One · Dokumente · seit 24.12.2026"
    );
    // a copy is made anew; what a device reads itself needs none
    assert!(app.built().node(&Target::ShareAgain(1)).is_none());
    places.borrow_mut().now = DAY + 3 * 86_400;
    press(&mut app, Target::ShareAgain(0));
    app.poll().unwrap();
    app.ui.layout();
    assert_eq!(places.borrow().shares.len(), 2);
    assert_eq!(
        said(&app, &Target::Share(0)),
        "mousepad · Dokumente · seit 27.12.2026"
    );
    // the item is gone: the row says so, and shows the folder it lay in
    std::fs::remove_dir_all(r.path("documents/Verträge")).unwrap();
    press(&mut app, Target::SharedPage);
    assert_eq!(
        said(&app, &Target::Share(1)),
        "KM One · Original nicht mehr da"
    );
    assert!(app.built().node(&Target::ShareAgain(0)).is_none());
    press(&mut app, Target::Share(0));
    assert_eq!(app.state.folder, Loc::root(AreaId::Documents));
    assert!(app.state.error.is_none());
    // "Stop" ends exactly this one, then the other
    press(&mut app, Target::SharedPage);
    press(&mut app, Target::Unshare(0));
    assert_eq!(notice(&app), Some("files.notice.unshared"));
    let left: Vec<String> = (places.borrow().shares.iter())
        .map(|s| s.target.clone())
        .collect();
    assert_eq!(left, ["mesh:km1"]);
    press(&mut app, Target::Unshare(0));
    // nothing left: how it is done, and the way to a folder
    assert!(app.built().node(&Target::Share(0)).is_none());
    app.state.folder = Loc::root(AreaId::Home);
    let mut listed = app.state.places.iter();
    let start = Target::Place(listed.position(|a| *a == AreaId::Documents).unwrap());
    let nodes = nodes_of(&app, &start);
    assert_eq!(
        nodes.len(),
        2,
        "the sidebar and the button of the empty page"
    );
    click(&mut app, nodes[1]);
    assert_eq!(app.state.folder, Loc::root(AreaId::Documents));
    assert_eq!(app.state.sides.over.page, Page::Folder);
}

/// (G1, 2026-12-26: the row read "oyd6y43whaq4bdhcr56b · …" after the phone was unpaired.)
#[test]
fn a_share_for_a_device_that_is_not_paired_any_more_is_said_in_words_and_can_end() {
    let (r, places) = world();
    places.borrow_mut().shares.push(Share {
        id: "s1".into(),
        target: "mesh:oyd6y43whaq4bdhcr56b".into(),
        place: "files://documents/Vertr%C3%A4ge".into(),
        folder: true,
        since: DAY,
    });
    for (lang, words) in [
        (Lang::De, "Gerät, das gerade nicht im Verbund ist"),
        (Lang::En, "Device not in your mesh now"),
    ] {
        let mut app = start(&r, &places, lang, WIDE);
        press(&mut app, Target::SharedPage);
        let line = said(&app, &Target::Share(0));
        assert!(line.starts_with(words), "{line}");
        assert!(app.built().node(&Target::Unshare(0)).is_some());
    }
    let mut app = start(&r, &places, Lang::De, WIDE);
    press(&mut app, Target::SharedPage);
    press(&mut app, Target::Unshare(0));
    assert!(places.borrow().shares.is_empty());
}

/// Chooses entry `at` of the phone's places menu.
fn go(app: &mut App, at: u32) {
    let menu = node(app, &Target::PlacesMenu);
    click(app, menu);
    assert_eq!(app.ui.menu_owner(), Some(menu), "the menu is open");
    app.ui.close_menu();
    act(app, menu, ActionKind::MenuChosen(1000 + at));
}

#[test]
fn a_phone_reaches_the_areas_the_shares_and_the_devices() {
    let (r, places) = world();
    let mut app = start(&r, &places, Lang::De, PHONE);
    assert!(
        app.built().node(&Target::SharedPage).is_none(),
        "no sidebar"
    );
    // (after the places, the drives, the trash and the start page)
    let first = (app.state.places.len() + app.state.drives.len()) as u32 + 2;
    go(&mut app, first);
    assert_eq!(app.state.sides.over.page, Page::Device);
    let tile = app.ui.rect(node(&app, &Target::Area(0))).unwrap();
    assert!(tile.x >= 0.0 && tile.x + tile.w <= PHONE.w, "{tile:?}");
    press(&mut app, Target::Area(0));
    assert_eq!(app.state.folder, Loc::root(AreaId::Separate(APP.into())));
    go(&mut app, first + 1);
    assert_eq!(app.state.sides.over.page, Page::Shared);
    go(&mut app, first + 2);
    assert_eq!(app.state.folder, Loc::root(AreaId::Peer("km1".into())));
    // more drives than a menu holds: it still opens, and the shares stay in reach
    let drive = app.state.drives[0].clone();
    app.state.drives = vec![drive; 20];
    app.rebuild().unwrap();
    go(&mut app, 14);
    assert_eq!(app.state.folder, Loc::root(AreaId::Peer("km1".into())));
}

/// Writes the picture of the window.
fn shot(app: &mut App, to: Option<&std::path::Path>, name: &str) {
    let picture = Image::from_canvas(&render(&mut app.ui).unwrap());
    if let Some(dir) = to {
        std::fs::create_dir_all(dir).unwrap();
        let file = dir.join(format!("{name}.png"));
        write_atomic(&file, &picture.encode_png().unwrap()).unwrap();
    }
}

/// Opens the menu of `name` with the pointer and goes to "Share with ▸" with the keys.
fn open_share_with(app: &mut App, name: &str) {
    let item = node(app, &Target::Item(name.into()));
    click(app, item);
    let item = node(app, &Target::Item(name.into()));
    click_with(app, item, Modifiers::default(), PointerButton::Secondary);
    let menu = ultar_files::view::item_menu(&app.state);
    let at = |i: &MenuItem| i.id == Command::ShareWith.id();
    let at = menu.items.iter().position(at).unwrap();
    for _ in 0..40 {
        if app.ui.menu_position().and_then(|(_, on)| on) == Some(at) {
            break;
        }
        key(app, Key::ArrowDown, Modifiers::default());
    }
    key(app, Key::Enter, Modifiers::default());
    let path = app.ui.menu_position().map(|(path, _)| path.to_vec());
    assert_eq!(path, Some(vec![at]), "the submenu is open");
}

#[test]
fn the_page_and_the_menu_fit_in_every_language() {
    let to = std::env::var_os("ULTAR_FILES_SHOTS").map(std::path::PathBuf::from);
    let to = to.as_deref();
    for lang in [Lang::De, Lang::En, Lang::Ar] {
        for (screen, size) in [("", WIDE), ("-handy", PHONE)] {
            let (r, places) = world();
            let tag = format!("{}{screen}", lang.code());
            let mut app = start(&r, &places, lang, size);
            app.state.sides.over.page = Page::Shared;
            app.reload();
            app.rebuild().unwrap();
            shot(&mut app, to, &format!("SharedFoldersNone-{tag}"));
            app.state.sides.over.page = Page::Folder;
            app.reload();
            app.rebuild().unwrap();
            choose(&mut app, "Verträge", SHARE_APP);
            choose(&mut app, "Verträge", SHARE_DEVICE);
            choose(&mut app, "Budget 2027.xlsx", SHARE_DEVICE + 1);
            app.state.notice = None;
            app.ui
                .toasts()
                .into_iter()
                .for_each(|t| app.ui.hide_toast(t));
            open_share_with(&mut app, "Verträge");
            for level in 0..2 {
                let m = app.ui.menu_rect(level).unwrap();
                let inside = m.x >= 0.0 && m.x + m.w <= size.w && m.y + m.h <= size.h;
                assert!(inside, "{tag} {level}: {m:?}");
            }
            shot(&mut app, to, &format!("ShareWith-{tag}"));
            app.ui.close_menu();
            choose(&mut app, "Verträge", SHARE_PAGE);
            for i in 0..3 {
                let row = app.ui.rect(node(&app, &Target::Share(i))).unwrap();
                let stop = app.ui.rect(node(&app, &Target::Unshare(i))).unwrap();
                assert!(row.x >= 0.0 && row.x + row.w <= size.w, "{tag}: {row:?}");
                assert!(
                    stop.x >= row.x && stop.x + stop.w <= row.x + row.w,
                    "{tag}: {stop:?}"
                );
            }
            shot(&mut app, to, &format!("SharedFolders-{tag}"));
            app.state.sides.over.page = Page::Device;
            app.reload();
            app.rebuild().unwrap();
            shot(&mut app, to, &format!("ExplorerDevice-{tag}"));
        }
    }
}
