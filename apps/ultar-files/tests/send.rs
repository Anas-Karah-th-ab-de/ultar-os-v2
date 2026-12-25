//! "Send to device" (`docs/archiv/integration/ultar-mesh.md`): the one file the person selected
//! is offered to a paired device by its place – the launcher makes the ticket for it, the
//! mesh never names a file. The context menu of the items offers it ("Send to device ▸"
//! with the devices as its submenu); the first tests drive the command itself.
mod common;

use common::*;
use ultar_bus::messages::filepick::{request_uri, Purpose};
use ultar_bus::messages::mesh::DeviceKind;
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
        kind: DeviceKind::Phone,
        reachable: true,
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
    fake.borrow_mut().mesh.devices = vec![pc()];
    assert_eq!(app.send_targets(), vec![pc()]);
    // nothing selected: nothing is sent
    app.state.selected = Vec::new();
    app.send_to_device("pc");
    assert!(fake.borrow().mesh.sent.is_empty());
    assert_eq!(notice(&app), None);
    // the one file the person selected, named by its place
    app.state.selected = vec!["b.txt".into()];
    app.send_to_device("");
    assert!(fake.borrow().mesh.sent.is_empty(), "no device named");
    app.send_to_device("pc");
    let sent = fake.borrow().mesh.sent.clone();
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
    assert_eq!(fake.borrow().mesh.sent.len(), 1);
    assert_eq!(notice(&app), Some("files.notice.send_no_device"));
    // several files and a folder (board ExplorerSendTo, B9): each file is offered, and each
    // file in the folder (the mesh takes files)
    app.state.selected = ["b.txt", "c.txt", "sub"].map(str::to_owned).to_vec();
    app.send_to_device("pc");
    let sent: Vec<String> = fake.borrow().mesh.sent[1..]
        .iter()
        .map(|s| s.0.clone())
        .collect();
    assert_eq!(
        sent,
        [
            "/data/ultar/areas/documents/b.txt",
            "/data/ultar/areas/documents/c.txt",
            "/data/ultar/areas/documents/sub/x.txt"
        ]
    );
}

/// Board ExplorerSendTo: a paired device that is not connected now is named greyed out; its
/// entry chooses nothing and nothing is sent to it. Connected again, it takes files.
#[test]
fn a_device_that_is_not_connected_is_greyed_out_and_gets_nothing() {
    let root = root();
    let (mut app, fake) = app(&root, Mode::Window, Lang::En, Some("files://documents/"));
    let entry = Command::SendToDevice.id();
    let away = Device {
        reachable: false,
        ..phone()
    };
    fake.borrow_mut().mesh.devices = vec![pc(), away];
    app.poll().unwrap();
    app.state.selected = vec!["b.txt".into()];
    let shown = menu(&app);
    let send = shown.iter().find(|i| i.id == entry).unwrap();
    let devices = &send.submenu.as_ref().unwrap().items;
    let state: Vec<(u32, bool)> = devices.iter().map(|i| (i.id, i.disabled)).collect();
    assert_eq!(
        state,
        [
            (SEND_DRIVE, false),
            (SEND_TARGET, false),
            (SEND_TARGET + 1, true)
        ]
    );
    // the greyed-out entry, chosen anyway, and the call by its id: nothing is sent
    let items = app.built().items.unwrap();
    act(
        &mut app,
        items,
        ultar_ui::event::ActionKind::MenuChosen(SEND_TARGET + 1),
    );
    app.send_to_device("phone");
    assert!(fake.borrow().mesh.sent.is_empty());
    // counter-check: the connected PC takes the file
    act(
        &mut app,
        items,
        ultar_ui::event::ActionKind::MenuChosen(SEND_TARGET),
    );
    assert_eq!(fake.borrow().mesh.sent.len(), 1);
    // connected again: the phone takes it too
    fake.borrow_mut().mesh.devices[1].reachable = true;
    app.poll().unwrap();
    app.send_to_device("phone");
    assert_eq!(fake.borrow().mesh.sent.len(), 2);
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
    fake.borrow_mut().mesh.devices = vec![pc()];
    app.state.selected = vec!["b.txt".into()];
    app.send_to_device("pc");
    assert!(fake.borrow().mesh.sent.is_empty());
}

fn phone() -> Device {
    Device {
        id: "phone".into(),
        name: "KM One".into(),
        kind: DeviceKind::Phone,
        reachable: true,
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

/// "Send to ▸" (board ExplorerSendTo): the drive first, then the devices; devices while a
/// file or a folder is selected; nowhere to send to: no entry – nothing in the menu that does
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
    fake.borrow_mut().mesh.devices = vec![pc(), phone()];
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
    // a folder alone goes to the drive and to the devices (its files)
    app.state.selected = vec!["sub".into()];
    assert_eq!(
        submenu_ids(&menu(&app), entry),
        [SEND_DRIVE, SEND_TARGET, SEND_TARGET + 1]
    );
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
    fake.borrow_mut().mesh.devices.clear();
    app.poll().unwrap();
    let usb = node(&app, &Target::Drive(0));
    click(&mut app, usb);
    app.state.selected = vec!["b.txt".into()];
    assert!(!menu(&app).iter().any(|i| i.id == entry));
}

/// OFFEN-PLAN 6.1d: "Send to…" in the menu of a desktop icon. Files opens with the item
/// selected and the targets as a menu; the address itself sends nothing, a choice does.
#[test]
fn the_desktop_asks_for_the_targets_and_the_person_chooses() {
    let root = root();
    root.write("desktop/Plan.txt", b"x");
    let uri = "files://desktop/Plan.txt?action=send";
    let (mut app, fake) = app(&root, Mode::Window, Lang::En, Some(uri));
    assert_eq!(app.state.selected, ["Plan.txt"]);
    assert!(app.ui.menu_owner().is_some(), "the drive is offered");
    // a device appears: the menu stays and names it too
    fake.borrow_mut().mesh.devices = vec![pc()];
    app.poll().unwrap();
    let owner = app.ui.menu_owner().expect("the menu is still open");
    assert!(fake.borrow().mesh.sent.is_empty(), "nothing goes by itself");
    menu_key(&mut app, Key::ArrowDown);
    menu_key(&mut app, Key::ArrowDown);
    menu_key(&mut app, Key::Enter);
    let sent = fake.borrow().mesh.sent.clone();
    let plan = "/data/ultar/areas/desktop/Plan.txt".to_owned();
    assert_eq!(sent, [(plan, "pc".to_owned())], "owner {owner:?}");
    // closed without a choice: it does not come back with the next change
    let (mut app, fake) = common::app(&root, Mode::Window, Lang::En, Some(uri));
    menu_key(&mut app, Key::Escape);
    assert_eq!(app.ui.menu_owner(), None);
    fake.borrow_mut().mesh.devices = vec![pc()];
    app.poll().unwrap();
    assert_eq!(app.ui.menu_owner(), None);
    assert!(fake.borrow().mesh.sent.is_empty());
}

/// OFFEN-PLAN 6.1d: the context menu of one selected file has "Send to device ▸" with the
/// paired devices; a click selects the file, the secondary click opens the menu, the keys
/// go to the entry and into its submenu, and Enter offers the file to the device chosen.
#[test]
fn the_context_menu_sends_the_one_selected_file_to_the_chosen_device() {
    let root = root();
    let (mut app, fake) = app(&root, Mode::Window, Lang::En, Some("files://documents/"));
    let entry = Command::SendToDevice.id();
    fake.borrow_mut().mesh.devices = vec![pc(), phone()];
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
        fake.borrow().mesh.sent,
        [(
            "/data/ultar/areas/documents/b.txt".to_owned(),
            "phone".to_owned()
        )]
    );
    assert_eq!(notice(&app), Some("files.notice.sent"));

    // a device that went away leaves the menu with the next look at the mesh
    fake.borrow_mut().mesh.devices.clear();
    app.poll().unwrap();
    assert_eq!(
        submenu_ids(&menu(&app), entry),
        [SEND_DRIVE],
        "the drive stays"
    );
    let stale = ultar_ui::event::ActionKind::MenuChosen(SEND_TARGET + 1);
    act(&mut app, file, stale);
    assert_eq!(
        fake.borrow().mesh.sent.len(),
        1,
        "an old choice sends nothing"
    );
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
