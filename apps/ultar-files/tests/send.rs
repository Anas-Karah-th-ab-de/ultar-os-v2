//! "Send to device" (`docs/integration/ultar-mesh.md`): the one file the person selected
//! is offered to a paired device by its place – the launcher makes the ticket for it, the
//! mesh never names a file. The context menu of the items offers it ("Send to device ▸"
//! with the devices as its submenu); the first tests drive the command itself.
mod common;

use common::*;
use ultar_bus::messages::filepick::{request_uri, Purpose};
use ultar_files::action::{Command, Target, SEND_DRIVE, SEND_TARGET};
use ultar_files::service::Device;
use ultar_files::{App, Mode};
use ultar_i18n::Lang;
use ultar_ui::event::{Event, Key, Modifiers, PointerButton};
use ultar_ui::widgets::MenuItem;

fn root() -> Root {
    let root = Root::new();
    root.write("documents/b.txt", b"b");
    root.write("documents/c.txt", b"c");
    root.write("documents/sub/x.txt", b"x");
    root
}

fn pc() -> Device {
    Device {
        id: "pc".into(),
        name: "PC".into(),
    }
}

fn notice(app: &ultar_files::App) -> Option<&'static str> {
    app.state.notice.as_ref().map(|n| n.key)
}

#[test]
fn the_one_selected_file_is_offered_to_the_paired_device() {
    let root = root();
    let (mut app, fake) = app(&root, Mode::Window, Lang::En, Some("files://documents/"));
    assert!(app.send_targets().is_empty(), "no device: nothing to offer");
    fake.borrow_mut().mesh_devices = vec![pc()];
    assert_eq!(app.send_targets(), vec![pc()]);
    // nothing selected, a folder: nothing is sent (the mesh takes files)
    for selected in [vec![], vec!["sub"]] {
        app.state.selected = selected.into_iter().map(str::to_owned).collect();
        app.send_to_device("pc");
        assert!(fake.borrow().sent.is_empty());
        assert_eq!(notice(&app), None);
    }
    // the one file the person selected, named by its place
    app.state.selected = vec!["b.txt".into()];
    app.send_to_device("");
    assert!(fake.borrow().sent.is_empty(), "no device named");
    app.send_to_device("pc");
    let sent = fake.borrow().sent.clone();
    assert_eq!(
        sent,
        [(
            "/data/ultar/areas/documents/b.txt".to_owned(),
            "pc".to_owned()
        )]
    );
    assert_eq!(notice(&app), Some("files.notice.sent"));
    // a device that is not there (any more): said, nothing sent
    app.send_to_device("phone");
    assert_eq!(fake.borrow().sent.len(), 1);
    assert_eq!(notice(&app), Some("files.notice.send_no_device"));
    // several files (board ExplorerSendTo, B9): each is offered; a folder among them is left out
    app.state.selected = ["b.txt", "c.txt", "sub"].map(str::to_owned).to_vec();
    app.send_to_device("pc");
    let sent: Vec<String> = fake.borrow().sent[1..]
        .iter()
        .map(|s| s.0.clone())
        .collect();
    assert_eq!(
        sent,
        [
            "/data/ultar/areas/documents/b.txt",
            "/data/ultar/areas/documents/c.txt"
        ]
    );
}

#[test]
fn a_picker_window_sends_nothing() {
    let root = root();
    let uri = request_uri(
        "files://documents/",
        Purpose::File,
        "00112233445566778899aabbccddeeff",
    )
    .unwrap();
    let (mut app, fake) = app(&root, Mode::Window, Lang::En, Some(&uri));
    fake.borrow_mut().mesh_devices = vec![pc()];
    app.state.selected = vec!["b.txt".into()];
    app.send_to_device("pc");
    assert!(fake.borrow().sent.is_empty());
}

fn phone() -> Device {
    Device {
        id: "phone".into(),
        name: "KM One".into(),
    }
}

/// The context menu of the selected items, as the view builds it now.
fn menu(app: &App) -> Vec<MenuItem> {
    ultar_files::view::item_menu(&app.state).items
}

/// A key for the open menu (the tree first, as the window does).
fn menu_key(app: &mut App, key: Key) {
    let out = app.ui.handle(Event::Key {
        key,
        modifiers: Modifiers::default(),
    });
    let mut actions = out.actions;
    actions.extend(app.ui.take_actions());
    app.actions(actions, true).unwrap();
    app.ui.layout();
}

/// The ids in the submenu of `entry` ("Send to device ▸") of the menu `shown`.
fn submenu_ids(shown: &[MenuItem], entry: u32) -> Vec<u32> {
    let send = shown.iter().find(|i| i.id == entry).expect("the entry");
    let submenu = send.submenu.as_ref().expect("its submenu");
    submenu.items.iter().map(|i| i.id).collect()
}

/// With the menu `shown` open: the keys go down to `entry`, Enter opens its submenu on the
/// first device, `down` more steps, Enter chooses.
fn choose_by_keys(app: &mut App, shown: &[MenuItem], entry: u32, down: usize) {
    let steps = shown
        .iter()
        .filter(|i| !i.disabled)
        .position(|i| i.id == entry)
        .expect("the entry can be reached");
    for _ in 0..=steps {
        menu_key(app, Key::ArrowDown);
    }
    menu_key(app, Key::Enter);
    for _ in 0..down {
        menu_key(app, Key::ArrowDown);
    }
    menu_key(app, Key::Enter);
}

/// "Send to ▸" (board ExplorerSendTo): the drive first, then the devices; devices only while
/// a plain file is selected; nowhere to send to: no entry – nothing in the menu that does
/// nothing.
#[test]
fn the_entry_offers_the_drives_and_the_devices() {
    let root = root();
    let (mut app, fake) = app(&root, Mode::Window, Lang::En, Some("files://documents/"));
    let entry = Command::SendToDevice.id();
    app.state.selected = vec!["b.txt".into()];
    assert_eq!(
        submenu_ids(&menu(&app), entry),
        [SEND_DRIVE],
        "no device: the drive only"
    );
    fake.borrow_mut().mesh_devices = vec![pc(), phone()];
    app.poll().unwrap();
    assert_eq!(
        submenu_ids(&menu(&app), entry),
        [SEND_DRIVE, SEND_TARGET, SEND_TARGET + 1]
    );
    for selected in [vec!["b.txt", "c.txt"], vec!["b.txt", "sub"]] {
        app.state.selected = selected.into_iter().map(str::to_owned).collect();
        assert_eq!(
            submenu_ids(&menu(&app), entry),
            [SEND_DRIVE, SEND_TARGET, SEND_TARGET + 1]
        );
    }
    // a folder alone goes to the drive, not to a device
    app.state.selected = vec!["sub".into()];
    assert_eq!(submenu_ids(&menu(&app), entry), [SEND_DRIVE]);
    // the drive copies the selection to its top
    app.state.selected = ["b.txt", "sub"].map(str::to_owned).to_vec();
    let items = app.built().items.unwrap();
    act(
        &mut app,
        items,
        ultar_ui::event::ActionKind::MenuChosen(SEND_DRIVE),
    );
    assert!(exists(&root.path("removable/USB/b.txt")));
    assert!(exists(&root.path("removable/USB/sub/x.txt")));
    // in the drive's own folder it is not offered
    fake.borrow_mut().mesh_devices.clear();
    app.poll().unwrap();
    let usb = node(&app, &Target::Drive(0));
    click(&mut app, usb);
    app.state.selected = vec!["b.txt".into()];
    assert!(!menu(&app).iter().any(|i| i.id == entry));
}

/// OFFEN-PLAN 6.1d: the context menu of one selected file has "Send to device ▸" with the
/// paired devices; a click selects the file, the secondary click opens the menu, the keys
/// go to the entry and into its submenu, and Enter offers the file to the device chosen.
#[test]
fn the_context_menu_sends_the_one_selected_file_to_the_chosen_device() {
    let root = root();
    let (mut app, fake) = app(&root, Mode::Window, Lang::En, Some("files://documents/"));
    let entry = Command::SendToDevice.id();
    fake.borrow_mut().mesh_devices = vec![pc(), phone()];
    app.poll().unwrap();

    // the person's way: click the file, open its menu, go to the entry, choose the phone
    let file = node(&app, &Target::Item("b.txt".into()));
    click(&mut app, file);
    assert_eq!(app.state.selected, ["b.txt"]);
    let shown = menu(&app);
    click_with(
        &mut app,
        file,
        Modifiers::default(),
        PointerButton::Secondary,
    );
    assert_eq!(
        app.ui.menu_owner(),
        Some(file),
        "the menu of the file is open"
    );
    // the drive, then the PC, then the phone
    choose_by_keys(&mut app, &shown, entry, 2);
    assert_eq!(app.ui.menu_owner(), None, "the menu closed");
    assert_eq!(
        fake.borrow().sent,
        [(
            "/data/ultar/areas/documents/b.txt".to_owned(),
            "phone".to_owned()
        )]
    );
    assert_eq!(notice(&app), Some("files.notice.sent"));

    // a device that went away leaves the menu with the next look at the mesh
    fake.borrow_mut().mesh_devices.clear();
    app.poll().unwrap();
    assert_eq!(
        submenu_ids(&menu(&app), entry),
        [SEND_DRIVE],
        "the drive stays"
    );
    let stale = ultar_ui::event::ActionKind::MenuChosen(SEND_TARGET + 1);
    act(&mut app, file, stale);
    assert_eq!(fake.borrow().sent.len(), 1, "an old choice sends nothing");
}

#[test]
fn every_text_of_the_entry_exists_in_all_three_languages() {
    for lang in ["ar", "en", "de"] {
        let path = format!("{}/locales/{lang}.ftl", env!("CARGO_MANIFEST_DIR"));
        let text = std::fs::read_to_string(path).unwrap();
        assert!(
            text.lines()
                .any(|l| l.starts_with("files.cmd.send_to_device = ")),
            "{lang}"
        );
    }
}
