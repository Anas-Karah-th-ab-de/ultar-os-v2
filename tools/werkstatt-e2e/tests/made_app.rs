//! An app made from the kit (OFFEN-PLAN 11.13), as its program runs it (`ultar_appkit::program`):
//! in a real compositor (headless, in a thread) driven by the pointer alone, on a real bus with a
//! launcher that hands over the file the person chose, and with a camera service that shows a bar
//! code. The rows of the sheet are in the app's data after the yes, the scanned code finds its row,
//! and the app's own sheet lands at the chosen place, whole.

#[path = "../../../apps/ultar-appkit/tests/camera/mod.rs"]
mod camera;
mod world;

use camera::{barcode, wall, Camera, EAN};
use std::path::Path;
use std::time::{Duration, Instant};
use ultar_appkit::import;
use ultar_appkit::outside::Outside;
use ultar_appkit::program::Program;
use ultar_appkit::run::{Act, App, Bring, CameraFault, Note, Places};
use ultar_appkit::window::Target;
use ultar_appkit::{i18n, templates};
use ultar_camstream::proto::Status;
use ultar_office::sheet::Workbook;
use ultar_surface::client::{Client, WindowConfig};
use ultar_surface::ui::UiWindow;
use ultar_ui::paint::PaintEnv;
use ultar_ui::tokens::{InputMode, ThemeKind};
use ultar_ui::ui::Ui;
use ultar_ui::{Lang, Size};
use world::{Launcher, Screen};

const LIMIT: Duration = Duration::from_secs(120);

/// The app "Lager" from the template, with its window on `screen`.
fn made(screen: &Screen, dir: &Path, bus: &Launcher, camera: Option<&Camera>) -> Program {
    let tr = || i18n::translator(Lang::De);
    let env = PaintEnv::new(Lang::De, ThemeKind::Light).with_session(false);
    let ui = Ui::new(env, InputMode::Pointer, Size::new(960.0, 680.0), tr()).unwrap();
    let client = Client::with_stream(screen.client(), "app.local.lager").unwrap();
    let win = UiWindow::new(client, &WindowConfig::toplevel("Lager"), ui).unwrap();
    let plan = templates::make("stock", "Lager", &tr()).unwrap();
    let places = Places {
        data: dir.join("data"),
        seed: dir.join("app"),
        // an app of that profile has no area of the person
        out: None,
    };
    let socket = camera.map(|c| c.socket.clone());
    let outside = Outside::new("local.lager", Some(bus.socket()), socket);
    Program::new(win, App::open(plan, places), tr(), outside).unwrap()
}

/// The program's loop until `done`.
fn until(p: &mut Program, what: &str, done: impl Fn(&Program) -> bool) {
    let start = Instant::now();
    while !done(p) {
        let note = &p.app.note;
        assert!(start.elapsed() < LIMIT, "never: {what} ({note:?})");
        assert!(p.turn().unwrap(), "the window closed itself");
    }
}

/// Clicks what `act` stands on, with the pointer of the compositor.
fn click(p: &mut Program, screen: &Screen, act: Act) {
    let target = Target::Act(act);
    let node = p.built.node(&target);
    let node = node.unwrap_or_else(|| panic!("no button for {target:?}"));
    let ui = p.win.ui_mut();
    ui.scroll_into_view(node).unwrap();
    ui.layout();
    let middle = ui.rect(node).unwrap().center();
    p.win.draw().unwrap();
    let frame = screen.window();
    screen.point(frame.0 + f64::from(middle.x), frame.1 + f64::from(middle.y));
    screen.press(true);
    screen.press(false);
}

fn bring(step: Bring) -> Act {
    Act::Bring(step)
}

fn scan() -> Act {
    bring(Bring::Scan {
        table: "items".into(),
        field: "code".into(),
    })
}

/// A stock list as people keep it: other columns first, one row without a name.
fn list(dir: &Path) -> std::path::PathBuf {
    let mut book = Workbook::new();
    let names = field_names();
    let head = [
        "Farbe",
        names[1].as_str(),
        names[0].as_str(),
        names[2].as_str(),
    ];
    let rows = [
        ["rot", "'0012", "Schraube M4", "250"],
        ["blau", "'4006381333931", "Textmarker", "12"],
        ["", "'0014", "", "3"],
    ];
    for (r, row) in std::iter::once(&head).chain(&rows).enumerate() {
        for (c, text) in row.iter().enumerate() {
            book.sheets[0].set(r as u32, c as u32, text);
        }
    }
    let path = dir.join("Bestand 2026.xlsx");
    std::fs::write(&path, ultar_office::xlsx::write(&book).unwrap()).unwrap();
    path
}

fn field_names() -> Vec<String> {
    let plan = templates::make("stock", "Lager", &i18n::translator(Lang::De)).unwrap();
    let table = plan.table("items").unwrap();
    table.fields.iter().map(|f| f.name.clone()).collect()
}

#[test]
fn a_sheet_is_read_a_code_is_scanned_and_a_sheet_is_written() {
    let dir = world::dir("all");
    let camera = Camera::new(&dir.join("run"), Status::Ok, vec![wall(), barcode()]);
    let launcher = Launcher::new(&dir, Some(list(&dir)));
    let screen = Screen::new();
    let mut p = made(&screen, &dir, &launcher, Some(&camera));
    until(&mut p, "the window is there", |_| screen.shown());
    click(&mut p, &screen, Act::Screen(1));
    until(&mut p, "the entry screen", |p| p.app.screen == 1);

    click(&mut p, &screen, bring(Bring::Sheet("items".into())));
    until(&mut p, "the question", |p| p.app.intake.rows.is_some());
    let new = p.app.intake.rows.clone().unwrap();
    assert_eq!(new.file, "Bestand 2026.xlsx");
    assert_eq!((new.rows.len(), new.unfit.as_slice()), (2, [4].as_slice()));
    assert_eq!(new.unused, ["Farbe"]);
    assert!(p.app.rows_of("items").is_empty(), "nothing before the yes");
    click(&mut p, &screen, bring(Bring::Take));
    until(&mut p, "the rows", |p| p.app.note == Some(Note::Added(2)));
    let kept = std::fs::read_to_string(dir.join("data/rows-items.json")).unwrap();
    assert!(
        kept.contains("\"0012\"") && kept.contains("Textmarker"),
        "{kept}"
    );

    click(&mut p, &screen, scan());
    until(&mut p, "a code", |p| {
        !matches!(p.app.note, None | Some(Note::Added(_)))
    });
    assert_eq!(
        (&p.app.note, p.app.code.as_str()),
        (&Some(Note::Saved), EAN)
    );
    assert_eq!(p.app.chosen["items"], 1, "the row with that code");
    assert!(launcher.woken(), "the camera service was woken first");
    until(&mut p, "the camera is let go", |_| camera.free());

    // the second document of the template is the sheet
    click(&mut p, &screen, Act::Document(1));
    until(&mut p, "the sheet is written", |p| {
        matches!(&p.app.note, Some(Note::Written(_)))
    });
    let written = std::fs::read(launcher.saved()).unwrap();
    let book = import::book_from(&written, "x.xlsx").unwrap();
    let grid = import::grid_of(&book).unwrap();
    assert_eq!(grid[0], field_names());
    assert_eq!((grid[1][1].as_str(), grid.len()), ("0012", 3));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn choosing_nothing_changes_nothing_and_a_refused_camera_is_told() {
    let dir = world::dir("refused");
    let camera = Camera::new(&dir.join("run"), Status::Denied, Vec::new());
    let launcher = Launcher::new(&dir, None);
    let screen = Screen::new();
    let mut p = made(&screen, &dir, &launcher, Some(&camera));
    until(&mut p, "the window is there", |_| screen.shown());
    click(&mut p, &screen, Act::Screen(1));
    until(&mut p, "the entry screen", |p| p.app.screen == 1);
    click(&mut p, &screen, bring(Bring::Sheet("items".into())));
    until(&mut p, "the picker was closed", |_| launcher.asked() == 1);
    for _ in 0..5 {
        p.turn().unwrap();
    }
    assert_eq!((&p.app.note, &p.app.intake.rows), (&None, &None));
    // the button still answers
    click(&mut p, &screen, bring(Bring::Sheet("items".into())));
    until(&mut p, "asked again", |_| launcher.asked() == 2);
    click(&mut p, &screen, scan());
    until(&mut p, "the refusal", |p| p.app.note.is_some());
    let denied = Some(Note::Camera(CameraFault::Denied));
    assert_eq!((&p.app.note, &p.app.intake.scan), (&denied, &None));
    let _ = std::fs::remove_dir_all(&dir);
}
