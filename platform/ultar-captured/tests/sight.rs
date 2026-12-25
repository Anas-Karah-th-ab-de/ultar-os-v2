//! The real `ultar-captured` with the real compositor (headless, in this process), a window of
//! the toolkit and a foreign one without a tree: the helper gets the texts and controls of the
//! first, the text recognition reads the second, nobody else gets anything (OFFEN-PLAN 5.2a).

use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use ultar_bus::messages::capture_sight::{
    At, Kind, Node, Part, Region, SeenOutcome, Source, Tree, Window,
};
use ultar_bus::messages::ocr::{ReadOutcome, ReadReply, TextLine};
use ultar_bus::{BusError, Call, Client, ErrorCode};
use ultar_compositor::backend::Headless;
use ultar_compositor::{Compositor, Config, MonotonicClock, RightsTable};
use ultar_surface::client::{self, WindowConfig};
use ultar_surface::proto::Rights;
use ultar_surface::ui::UiWindow;
use ultar_svckit::testkit::{wait_until, World, WAIT};
use ultar_ui::layout::Sizing;
use ultar_ui::widgets::{Button, Label, PixelArea, Table, TextField};

const POLICY: &str = r#"
[[rule]]
identity = "system.captured"
register = ["capture"]
subscribe = ["session.state", "account.users"]
call = ["ocr.read"]

[[rule]]
identity = "system.ocrd"
register = ["ocr"]

[[rule]]
identity = "system.agentd"
call = ["capture.tree", "capture.at", "capture.region"]

[[rule]]
identity = "system.sessiond"
publish = ["session.state"]

[[rule]]
identity = "app.spy"
call = []
"#;

fn compositor(path: PathBuf, stop: Arc<AtomicBool>) {
    std::thread::spawn(move || {
        let mut rights = RightsTable::default();
        let both = Rights::CAPTURE.union(Rights::SIGHT);
        rights.grant(ultar_service::effective_uid(), both);
        let config = Config {
            rights,
            cursor: false,
            ..Config::default()
        };
        let mut comp = Compositor::new(
            config,
            Box::new(Headless::new(&[(800, 600)])),
            Box::new(MonotonicClock::default()),
        );
        comp.set_listener(UnixListener::bind(&path).unwrap())
            .unwrap();
        while !stop.load(Ordering::SeqCst) {
            let _ = comp.dispatch(Some(Duration::from_millis(5)));
        }
    });
}

/// A window with a form and a table; it ends with the compositor.
fn form(socket: PathBuf) {
    std::thread::spawn(move || {
        let env = ultar_ui::paint::PaintEnv::new(ultar_ui::Lang::Ar, Default::default());
        let tr = ultar_i18n::Translator::empty(ultar_ui::Lang::Ar);
        let mode = ultar_ui::tokens::InputMode::Pointer;
        let size = ultar_ui::Size::new(400.0, 300.0);
        let mut ui = ultar_ui::ui::Ui::new(env, mode, size, tr).unwrap();
        let root = ui.root();
        let name = TextField::new(Label::data("Name")).text("Amal");
        ui.add(root, name).unwrap();
        let secret = TextField::password(Label::data("Kennwort")).text("geheim-4711");
        ui.add(root, secret).unwrap();
        ui.add(root, Button::new(Label::data("Sichern"))).unwrap();
        let columns = vec![Label::data("Datei"), Label::data("Größe")];
        let table = Table::new(Label::data("Dateien"), columns)
            .rows(vec![vec![Label::data("a.txt"), Label::data("12 KB")]]);
        ui.add(root, table).unwrap();
        // a picture (a web page, a scan): its text is read from the pixels
        let area = PixelArea::new(Label::data("Seite"));
        ui.add_sized(root, area, Sizing::grow(1)).unwrap();
        let client = client::Client::connect(&socket, "org.ultar.form").unwrap();
        let mut win = UiWindow::new(client, &WindowConfig::toplevel("Formular"), ui).unwrap();
        while win.dispatch(Some(Duration::from_millis(20))).is_ok() {}
    });
}

/// A foreign window: pixels, no tree. It ends with the compositor.
fn foreign(socket: PathBuf) {
    std::thread::spawn(move || {
        let mut client = client::Client::connect(&socket, "wine.app").unwrap();
        let config = WindowConfig::toplevel("Rechnung.exe");
        let mut window = client::Window::create(&mut client, &config).unwrap();
        while let Ok(Some(event)) = client.next_event(None) {
            window.handle(&event);
            let Some(c) = window.configure().filter(|_| window.can_draw()) else {
                continue;
            };
            let size = (c.width, c.height);
            let pixels = vec![0xff; size.0 as usize * size.1 as usize * 4];
            if window.present(&mut client, &pixels, size, &[]).is_err() {
                return;
            }
        }
    });
}

fn call<C: Call>(client: &Client, c: &C) -> Result<C::Reply, BusError> {
    client.call(c, Duration::from_secs(20))
}

fn region(helper: &Client) -> Vec<Window> {
    match call(helper, &Region::default()).unwrap().outcome {
        SeenOutcome::Windows(windows) => windows,
        _ => Vec::new(),
    }
}

fn find<'a>(window: &'a Window, name: &str) -> &'a Node {
    let found = window.nodes.iter().find(|n| n.name == name);
    found.unwrap_or_else(|| panic!("no {name} in {window:?}"))
}

fn check_the_form(form: &Window) {
    assert_eq!((form.kind, form.source), (Kind::Window, Source::Told));
    assert_eq!(form.title, "Formular");
    assert_eq!(find(form, "Name").value, "Amal");
    let secret = find(form, "Kennwort");
    assert_eq!(
        (secret.role.as_str(), secret.value.as_str()),
        ("password_field", "")
    );
    assert!(!format!("{form:?}").contains("geheim"));
    let cell = form
        .nodes
        .iter()
        .find(|n| n.role == "cell" && n.name == "12 KB");
    assert_eq!(cell.unwrap().label, "Größe");
    let page = form.nodes.iter().position(|n| n.name == "Seite").unwrap();
    assert_eq!(form.nodes[page].role, "image");
    let read = &form.nodes[page + 1];
    assert_eq!(
        (read.role.as_str(), read.name.as_str()),
        ("text", "Summe 120,00")
    );
}

fn daemon(world: &World, socket: &Path) -> ultar_svckit::testkit::Daemon {
    let homes = world.subdir("home");
    let args = [
        "--compositor",
        socket.to_str().unwrap(),
        "--homes",
        homes.to_str().unwrap(),
        "--no-chown",
        "yes",
    ];
    let program = env!("CARGO_BIN_EXE_ultar-captured");
    world.spawn(program, "system.captured", &args)
}

/// The text recognition: every picture says one line.
fn reader(world: &World) {
    world.serve("system.ocrd", "ocr", |request| {
        let line = TextLine {
            text: "Summe 120,00".into(),
            w: 40,
            h: 10,
            ..TextLine::default()
        };
        let outcome = ReadOutcome::Lines(vec![line]);
        let _ = request.reply(&ReadReply { outcome });
    });
}

/// A corner of the screen where no window is.
const CORNER: Region = Region {
    output: None,
    part: Part {
        x: 0,
        y: 0,
        w: 5,
        h: 5,
    },
};

/// The pixel in the middle of the button: the button, and no other control.
fn check_the_button(helper: &Client, form: &Window) {
    let (x, y, w, h) = find(form, "Sichern").place;
    let point = Some((0, x as u32 + w / 2, y as u32 + h / 2));
    let SeenOutcome::Windows(there) = call(helper, &At { point }).unwrap().outcome else {
        panic!("nothing there");
    };
    assert_eq!(there[0].nodes.last().unwrap().name, "Sichern");
    assert!(there[0].nodes.iter().all(|n| n.name != "Name"));
}

fn check_nobody_else(spy: &Client) {
    for refused in [
        spy.call(&Tree {}, WAIT).err(),
        spy.call(&At::default(), WAIT).err(),
        spy.call(&Region::default(), WAIT).err(),
    ] {
        let denied = BusError::Remote(ErrorCode::PermissionDenied);
        assert_eq!(refused.map(|e| e.to_string()), Some(denied.to_string()));
    }
}

#[test]
fn the_helper_gets_texts_and_controls_and_never_a_password() {
    const IDS: [&str; 4] = ["system.captured", "system.ocrd", "system.agentd", "app.spy"];
    let world = World::new("sight", POLICY, &IDS);
    let socket = world.dir.join("compositor.sock");
    let stop = Arc::new(AtomicBool::new(false));
    let mut service = daemon(&world, &socket);
    reader(&world);
    let helper = world.client("system.agentd");
    let front = || call(&helper, &Tree {}).map(|r| r.outcome);
    let is = |wanted: SeenOutcome| wait_until(WAIT, || front().is_ok_and(|o| o == wanted));
    assert!(is(SeenOutcome::NoDisplay));
    compositor(socket.clone(), stop.clone());
    assert!(is(SeenOutcome::Nothing));
    form(socket.clone());
    assert!(wait_until(WAIT, || region(&helper).len() == 1));
    let SeenOutcome::Windows(windows) = front().unwrap() else {
        panic!("no window in front");
    };
    check_the_form(&windows[0]);
    check_the_button(&helper, &windows[0]);

    foreign(socket.clone());
    let mut windows = Vec::new();
    assert!(wait_until(WAIT, || {
        windows = region(&helper);
        windows.len() == 2
    }));
    let foreign = windows.iter().find(|w| w.title == "Rechnung.exe").unwrap();
    assert_eq!(foreign.source, Source::Read);
    assert_eq!(foreign.nodes[0].name, "Summe 120,00");
    assert_eq!(
        call(&helper, &CORNER).unwrap().outcome,
        SeenOutcome::Nothing
    );
    check_nobody_else(&world.client("app.spy"));
    assert_eq!(service.terminate(), Some(0));
    stop.store(true, Ordering::SeqCst);
}
