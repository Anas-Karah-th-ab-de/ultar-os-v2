//! "Send to device" (`docs/integration/ultar-mesh.md`): the one file the person selected
//! is offered to a paired device by its place – the launcher makes the ticket for it, the
//! mesh never names a file. There is no menu entry yet (no approved board), so the tests
//! drive the command itself.
mod common;

use common::*;
use ultar_bus::messages::filepick::{request_uri, Purpose};
use ultar_files::service::Device;
use ultar_files::Mode;
use ultar_i18n::Lang;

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
    // nothing selected, several items, a folder: nothing is sent
    for selected in [vec![], vec!["b.txt", "c.txt"], vec!["sub"]] {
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
