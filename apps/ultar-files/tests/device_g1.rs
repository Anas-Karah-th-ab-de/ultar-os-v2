//! What the person saw on the testing device G1 on 24.12.2026: a raw placeholder in the search
//! field, a file's address that ended in "This is not a folder", the app's own state file among the
//! person's folders, kernel names for drives; and a drive behind a password (OFFEN-PLAN 9.9b).
mod common;

use common::*;
use ultar_bus::messages::volumes::DriveKind;
use ultar_files::action::{Command, Target};
use ultar_files::fs::{AreaId, Loc};
use ultar_files::model::Dialog;
use ultar_files::overview::Page;
use ultar_files::service::{Closed, Mounted};
use ultar_files::{App, Mode};
use ultar_i18n::Lang;
use ultar_ui::event::ActionKind;

fn root() -> Root {
    let r = Root::new();
    r.write("home/.ultar-files-start", b"pin\t\n");
    r.write("home/Notiz.txt", b"n");
    r.write("documents/a b.pdf", b"pdf");
    r.write("documents/.vorlage", b"v");
    r.write("removable/USB/old.txt", b"old");
    r
}

/// Every text of the window, as it is read out.
fn texts(app: &mut App) -> Vec<String> {
    let tree = app.ui.a11y_tree();
    let labels = tree.into_iter().flat_map(|n| [n.name, n.value]);
    let tr = app.ui.translator();
    let texts = labels.flatten().map(|l| l.resolve(tr).into_owned());
    // (without the marks around a value that keep its direction)
    let bare = texts.map(|t| t.replace(['\u{2068}', '\u{2069}'], ""));
    bare.collect()
}

fn items(app: &App) -> Vec<&str> {
    let all = app.state.items.iter();
    all.map(|i| i.entry.name.as_str()).collect()
}

/// Finding 1: "Suchen in {name}…" – the drive's name was not put in. No text of any page of the
/// window holds a brace, and the drive is called the same in every one of them.
#[test]
fn no_text_shows_its_placeholder() {
    let r = root();
    for lang in [Lang::Ar, Lang::De, Lang::En] {
        let (mut app, _) = app(&r, Mode::Window, lang, Some("files://documents/"));
        let shown = app.state.drives[0].name.clone();
        for page in [Target::Drive(0), Target::StartPage, Target::DevicePage] {
            let n = node(&app, &page);
            click(&mut app, n);
            let all = texts(&mut app);
            let raw: Vec<_> = all.iter().filter(|t| t.contains('{')).collect();
            assert!(raw.is_empty(), "{lang:?} {page:?}: {raw:?}");
            assert!(all.iter().any(|t| t == &shown), "{lang:?} {page:?}");
            if page == Target::Drive(0) {
                let field = app.ui.a11y_tree().into_iter();
                let label = field.filter_map(|n| n.name).filter(|l| {
                    let key = l.key_name();
                    key == Some("files.search")
                });
                let tr = app.ui.translator();
                let said: Vec<_> = label.map(|l| l.resolve(tr).into_owned()).collect();
                assert!(
                    said.iter().any(|t| t.contains(&shown)),
                    "{lang:?}: {said:?}"
                );
            }
        }
    }
}

/// Finding 2: the address of a file opens its folder with the file selected; so does one on a
/// drive; one that is not there still says so.
#[test]
fn the_address_of_a_file_shows_it_in_its_folder() {
    let r = root();
    for (uri, folder, file) in [
        ("files://documents/a%20b.pdf", AreaId::Documents, "a b.pdf"),
        (
            "file:///run/ultar/media/u/USB/old.txt",
            AreaId::Drive("USB".into()),
            "old.txt",
        ),
        ("files://documents/.vorlage", AreaId::Documents, ".vorlage"),
    ] {
        let (app, _) = app(&r, Mode::Window, Lang::De, Some(uri));
        assert_eq!(app.state.folder, Loc::root(folder), "{uri}");
        assert_eq!(app.state.selected, [file], "{uri}");
        assert_eq!((app.state.error, app.state.dialog.is_none()), (None, true));
    }
    let gone = "files://documents/weg.pdf";
    let (app, _) = app(&r, Mode::Window, Lang::De, Some(gone));
    assert!(app.state.error.is_some());
}

/// Finding 3: names that begin with a dot are hidden until the person wants them (menu of the
/// folder, Ctrl+H) – also in the other side; the trash and the save question still know them.
#[test]
fn names_with_a_dot_are_hidden_until_wanted() {
    let r = root();
    let (mut app, _) = app(&r, Mode::Window, Lang::De, Some("files://home/"));
    assert_eq!(items(&app), ["Notiz.txt"]);
    let menu = |app: &App| {
        let items = ultar_files::view::item_menu(&app.state).items;
        let mut items = items.into_iter();
        let entry = items.find(|i| i.id == Command::Hidden.id());
        entry.map(|i| i.checked)
    };
    assert_eq!(menu(&app), Some(Some(false)));
    let list = app.built().items.unwrap();
    act(&mut app, list, ActionKind::MenuChosen(Command::Hidden.id()));
    assert_eq!(items(&app).len(), 2, "{:?}", items(&app));
    assert_eq!(menu(&app), Some(Some(true)));
    let effects = ultar_files::panes::toggle_hidden(&mut app.state);
    app.apply(effects);
    assert_eq!(items(&app), ["Notiz.txt"]);
    // with something selected the menu is about that
    app.state.selected = vec!["Notiz.txt".into()];
    assert_eq!(menu(&app), None);
}

/// Finding of the names: the kernel's names (`usb0-2048`, `nvme0n1-411648`) are nowhere in the
/// window; a drive has its label, else what it is and how big.
#[test]
fn a_drive_is_never_called_by_the_kernels_name() {
    let r = root();
    r.write("removable/usb0-2048/x.txt", b"x");
    r.write("removable/nvme0n1-411648/y.txt", b"y");
    let (mut app, fake) = app(&r, Mode::Window, Lang::De, Some("files://documents/"));
    let kern = |name: &str, kind, internal| Mounted {
        id: format!("kern:{name}"),
        uri: format!("file:///media/{name}"),
        kind,
        size_bytes: 55_900_000_000,
        internal,
        read_only: internal,
        ..Mounted::default()
    };
    let list = vec![
        kern("usb0-2048", DriveKind::Usb, false),
        kern("nvme0n1-411648", DriveKind::Disk, true),
    ];
    fake.borrow_mut().drive_states.push_back(list);
    app.poll().unwrap();
    for page in [Target::Drive(0), Target::Drive(1), Target::DevicePage] {
        let n = node(&app, &page);
        click(&mut app, n);
        let all = texts(&mut app);
        let kernels = |t: &&String| t.contains("usb0") || t.contains("nvme0n1");
        let seen: Vec<_> = all.iter().filter(kernels).collect();
        assert!(seen.is_empty(), "{page:?}: {seen:?}");
        assert!(all.iter().any(|t| t == "USB-Speicher 52,0 GB"), "{all:?}");
        let disk = "Festplatte 52,0 GB (nur lesen)";
        assert!(all.iter().any(|t| t == disk), "{all:?}");
    }
    // the built-in disk has no "Eject"
    assert!(app.built().node(&Target::Eject(0)).is_some());
    assert!(app.built().node(&Target::Eject(1)).is_none());
}

/// The properties say where a file lies in the words of the window; until 25.12.2026 they showed
/// its address, on a stick with the kernel's name in it (`files://removable/usb0-2048/Fotos`).
#[test]
fn the_properties_say_the_place_by_its_name() {
    let r = root();
    r.write("removable/usb0-2048/Fotos/a.txt", b"x");
    let (mut app, fake) = app(&r, Mode::Window, Lang::De, Some("files://documents/"));
    let drive = Mounted {
        id: "kern:usb0-2048".into(),
        uri: "file:///media/usb0-2048".into(),
        kind: DriveKind::Usb,
        label: "URLAUB".into(),
        ..Mounted::default()
    };
    fake.borrow_mut().drive_states.push_back(vec![drive]);
    app.poll().unwrap();
    let on = |area, parts: &[&str]| {
        let top = Loc::root(area);
        parts.iter().fold(top, |l, part| l.child(part).unwrap())
    };
    let stick = on(AreaId::Drive("usb0-2048".into()), &["Fotos", "a.txt"]);
    for (loc, place) in [
        (stick, "URLAUB › Fotos"),
        (on(AreaId::Documents, &["a b.pdf"]), "Dokumente"),
    ] {
        app.state.dialog = Some(Dialog::Properties(loc));
        app.rebuild().unwrap();
        let all = texts(&mut app);
        assert!(all.iter().any(|t| t == place), "{place}: {all:?}");
        let address = |t: &&String| t.contains("files://") || t.contains("usb0");
        let seen: Vec<_> = all.iter().filter(address).collect();
        assert!(seen.is_empty(), "{seen:?}");
    }
}

/// OFFEN-PLAN 9.9b, 9.6a: an encrypted drive that is closed stands in the sidebar and on "This
/// device" (`files.locked`); a click asks for its password – in the system dialog, never here – and
/// once it is open it is shown. A partition of another system is on "This device" only.
#[test]
fn files_locked_opens_a_drive_with_its_password() {
    let r = root();
    r.write("removable/usb0-2048/geheim.txt", b"x");
    let (mut app, fake) = app(&r, Mode::Window, Lang::De, Some("files://documents/"));
    let closed = |id: &str, kind, internal| Closed {
        id: id.into(),
        kind,
        size_bytes: 64 << 30,
        internal,
    };
    let (stick, disk) = ("kern:usb0-2048", "kern:nvme0n1-4096");
    fake.borrow_mut().closed.drives = vec![
        closed(stick, DriveKind::Usb, false),
        closed(disk, DriveKind::Disk, true),
    ];
    fake.borrow_mut().drive_states.push_back(vec![usb()]);
    app.poll().unwrap();
    let in_sidebar = |app: &App, i| app.built().node(&Target::Locked(i)).is_some();
    assert!(in_sidebar(&app, 0) && !in_sidebar(&app, 1));
    let page = node(&app, &Target::DevicePage);
    click(&mut app, page);
    assert_eq!(app.state.sides.over.page, Page::Device);
    let unlock = node(&app, &Target::Locked(1));
    click(&mut app, unlock);
    assert_eq!(fake.borrow().closed.asked, [disk]);
    assert!(app.state.notice.is_none(), "the system dialog speaks");
    let unlock = node(&app, &Target::Locked(0));
    click(&mut app, unlock);
    assert_eq!(fake.borrow().closed.asked, [disk, stick]);
    // it opened: it is shown at once
    let opened = Mounted {
        id: stick.into(),
        uri: "file:///media/usb0-2048".into(),
        kind: DriveKind::Usb,
        ..Mounted::default()
    };
    fake.borrow_mut().closed.drives.remove(0);
    let now = vec![usb(), opened];
    fake.borrow_mut().drive_states.push_back(now);
    app.poll().unwrap();
    assert_eq!(
        app.state.folder,
        Loc::root(AreaId::Drive("usb0-2048".into()))
    );
    assert_eq!(items(&app), ["geheim.txt"]);
    // another password is being asked for: said here
    fake.borrow_mut().busy.push(disk.into());
    let page = node(&app, &Target::DevicePage);
    click(&mut app, page);
    let unlock = node(&app, &Target::Locked(0));
    click(&mut app, unlock);
    let notice = app.state.notice.as_ref().map(|n| n.key);
    assert_eq!(notice, Some("files.notice.unlock_busy"));
}
