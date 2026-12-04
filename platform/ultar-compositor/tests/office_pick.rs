//! The file dialog of Ultar Office (`external/ibis-office/pick`, `ultar-office-pick`) as a
//! real process against an in-process compositor: its window appears and is drawn, the
//! keyboard walks into a folder and takes a file (exit 0, the path on stdout), Escape
//! cancels (exit 1, nothing printed), and "save" answers with the chosen name and format.
//!
//! The program is built by this workspace but started as a process:
//! `ULTAR_OFFICE_PICK_BIN=<…/ultar-office-pick> [ULTAR_OFFICE_SHOTS=<dir>]
//!  cargo test -p ultar-compositor --test office_pick -- --nocapture`.
//! Without `ULTAR_OFFICE_PICK_BIN` it says so and passes (nothing was checked).

mod common;

use common::*;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;
use ultar_compositor::Compositor;
use ultar_surface::proto::OutputId;

const WAIT: Duration = Duration::from_secs(30);
const KEY_ESC: u16 = 1;
const KEY_ENTER: u16 = 28;
const KEY_DOWN: u16 = 108;

fn program() -> Option<String> {
    let found = std::env::var("ULTAR_OFFICE_PICK_BIN")
        .ok()
        .filter(|p| !p.is_empty());
    if found.is_none() {
        eprintln!("office_pick: ULTAR_OFFICE_PICK_BIN is not set – nothing was checked");
    }
    found
}

fn mapped(comp: &Compositor) -> usize {
    comp.state.windows.iter().filter(|w| w.mapped).count()
}

fn colours(comp: &mut Compositor) -> usize {
    comp.render_now();
    let Some(window) = comp.state.windows.iter().find(|w| w.mapped) else {
        return 0;
    };
    let c = window.content();
    let Some(frame) = comp.frame(OutputId(0)) else {
        return 0;
    };
    let mut seen = std::collections::HashSet::new();
    let (w, h) = (frame.width() as i32, frame.height() as i32);
    for y in (c.y.max(0)..(c.y + c.h as i32).min(h)).step_by(5) {
        for x in (c.x.max(0)..(c.x + c.w as i32).min(w)).step_by(5) {
            seen.insert(frame.data()[(y * w + x) as usize] & 0x00ff_ffff);
        }
    }
    seen.len()
}

fn shot(comp: &mut Compositor, name: &str) {
    let Some(dir) = std::env::var_os("ULTAR_OFFICE_SHOTS") else {
        return;
    };
    comp.render_now();
    let frame = comp.frame(OutputId(0)).unwrap();
    let rgba: Vec<u8> = frame
        .data()
        .iter()
        .flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8, 255])
        .collect();
    let image = ultar_ui::snapshot::Image {
        width: frame.width(),
        height: frame.height(),
        rgba,
    };
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        Path::new(&dir).join(format!("{name}.png")),
        image.encode_png().unwrap(),
    )
    .unwrap();
}

fn settle(comp: &mut Compositor, ms: u64) {
    for _ in 0..ms / 5 {
        comp.dispatch(Some(Duration::from_millis(5))).unwrap();
    }
}

fn press(comp: &mut Compositor, code: u16) {
    key(comp, code, true);
    key(comp, code, false);
    settle(comp, 250);
}

/// One granted area "documents" with one folder and one document in it.
fn areas(dir: &Path) -> (PathBuf, PathBuf) {
    let areas = dir.join("areas");
    let folder = areas.join("documents").join("contracts");
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join("contract.docx");
    std::fs::write(&file, b"PK").unwrap();
    (areas, file)
}

fn start(program: &str, socket: &Path, areas: &Path, args: &[&str]) -> Child {
    Command::new(program)
        .args(args)
        .env_remove("ULTAR_COMPOSITOR_SOCKET")
        .env("ULTAR_COMPOSITOR", socket)
        .env("ULTAR_APP_ID", "office-suite")
        .env("ULTAR_AREAS", areas)
        .env("ULTAR_LANG", "ar")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .unwrap()
}

/// Waits for the window, checks that it is drawn, and takes a picture.
fn shown(comp: &mut Compositor, tag: &str) {
    assert!(
        pump_until(comp, WAIT, |c| mapped(c) == 1),
        "no window within {WAIT:?}"
    );
    let mut drawn = 0;
    for _ in 0..50 {
        settle(comp, 100);
        drawn = colours(comp);
        if drawn >= 4 {
            break;
        }
    }
    shot(comp, tag);
    assert!(
        drawn >= 4,
        "the dialog shows {drawn} colour(s): nothing was drawn"
    );
}

/// Pumps until the process has ended; its exit code and what it printed.
fn ended(comp: &mut Compositor, mut app: Child) -> (i32, String) {
    let mut code = None;
    for _ in 0..(WAIT.as_millis() / 50) {
        settle(comp, 50);
        if let Some(status) = app.try_wait().unwrap() {
            code = status.code();
            break;
        }
    }
    let Some(code) = code else {
        let _ = app.kill();
        let _ = app.wait();
        panic!("the dialog did not end within {WAIT:?}");
    };
    let mut out = String::new();
    app.stdout.take().unwrap().read_to_string(&mut out).unwrap();
    assert!(
        pump_until(comp, WAIT, |c| mapped(c) == 0),
        "the ended dialog's window stayed"
    );
    (code, out)
}

#[test]
fn the_keyboard_opens_a_document() {
    let Some(program) = program() else { return };
    let mut comp = compositor(test_config(), &[(1280, 800)]);
    let dir = temp_dir("pick-open");
    let socket = listen(&mut comp, &dir);
    let (areas, file) = areas(&dir);
    let app = start(&program, &socket, &areas, &["open", "--ext", "docx"]);
    shown(&mut comp, "pick-1-open");
    // the area, the folder in it, the document in the folder
    for _ in 0..3 {
        press(&mut comp, KEY_DOWN);
        press(&mut comp, KEY_ENTER);
    }
    shot(&mut comp, "pick-2-walked");
    let (code, out) = ended(&mut comp, app);
    assert_eq!(
        (code, out.as_str()),
        (0, format!("{}\n", file.display()).as_str())
    );
}

#[test]
fn escape_cancels() {
    let Some(program) = program() else { return };
    let mut comp = compositor(test_config(), &[(1280, 800)]);
    let dir = temp_dir("pick-cancel");
    let socket = listen(&mut comp, &dir);
    let (areas, _) = areas(&dir);
    let app = start(&program, &socket, &areas, &["open"]);
    shown(&mut comp, "pick-3-cancel");
    press(&mut comp, KEY_ESC);
    let (code, out) = ended(&mut comp, app);
    assert_eq!((code, out.as_str()), (1, ""));
}

#[test]
fn save_answers_with_the_name_in_the_start_folder() {
    let Some(program) = program() else { return };
    let mut comp = compositor(test_config(), &[(1280, 800)]);
    let dir = temp_dir("pick-save");
    let socket = listen(&mut comp, &dir);
    let (areas, file) = areas(&dir);
    let folder = file.parent().unwrap();
    let app = start(
        &program,
        &socket,
        &areas,
        &[
            "save",
            "--start",
            folder.to_str().unwrap(),
            "--name",
            "report.docx",
            "--format",
            "Word:docx",
        ],
    );
    shown(&mut comp, "pick-4-save");
    // the name field has the focus in "save": Enter takes the suggested name
    press(&mut comp, KEY_ENTER);
    let (code, out) = ended(&mut comp, app);
    // line 1 the path, line 2 the index of the chosen format
    assert_eq!(
        (code, out.as_str()),
        (
            0,
            format!("{}\n0\n", folder.join("report.docx").display()).as_str()
        )
    );
}
