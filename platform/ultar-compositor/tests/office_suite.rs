//! Ultar Office (ibisOffice with the client of the Ultar compositor, `external/ibis-office`)
//! as a real process against an in-process compositor: its window appears, shows content,
//! takes a click and keys, opens a document, and ends when its window is closed.
//!
//! The program is not built by this workspace. The test runs where it is:
//! `ULTAR_OFFICE_BIN=<…/ibisOffice> [ULTAR_OFFICE_DOC=<a .docx>] [ULTAR_OFFICE_SHOTS=<dir>]
//!  cargo test -p ultar-compositor --test office_suite -- --nocapture`.
//! Without `ULTAR_OFFICE_BIN` it says so and passes (nothing was checked).

mod common;

use common::*;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;
use ultar_compositor::Compositor;
use ultar_surface::proto::OutputId;

const WAIT: Duration = Duration::from_secs(60);

fn mapped(comp: &Compositor) -> usize {
    comp.state.windows.iter().filter(|w| w.mapped).count()
}

/// How many different colours the window's content shows (a drawn UI has many; an empty or
/// one-colour buffer has one).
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
    for y in (c.y.max(0)..(c.y + c.h).min(h)).step_by(7) {
        for x in (c.x.max(0)..(c.x + c.w).min(w)).step_by(7) {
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

fn start(program: &str, socket: &Path, home: &Path, lang: &str, file: Option<&Path>) -> Child {
    let mut command = Command::new(program);
    command
        .env_remove("WAYLAND_DISPLAY")
        .env_remove("DISPLAY")
        .env("ULTAR_COMPOSITOR", socket)
        // as the launcher of this system tells an app: the compositor takes pointer shapes
        .env("ULTAR_POINTER_SHAPES", "1")
        .env("ULTAR_APP_ID", "office-suite")
        .env("HOME", home)
        .env("XDG_CONFIG_HOME", home.join("config"))
        .env("XDG_DATA_HOME", home.join("share"))
        .env("XDG_CACHE_HOME", home.join("cache"))
        .env("LANG", lang)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::inherit());
    if let Some(file) = file {
        command.arg(file);
    }
    command.spawn().unwrap()
}

fn settle(comp: &mut Compositor, ms: u64) {
    for _ in 0..ms / 5 {
        comp.dispatch(Some(Duration::from_millis(5))).unwrap();
    }
}

/// Waits (up to 20 s) until the window shows at least 8 colours; returns how many it shows.
fn wait_drawn(comp: &mut Compositor) -> usize {
    let mut drawn = 0;
    for _ in 0..200 {
        settle(comp, 100);
        drawn = colours(comp);
        if drawn >= 8 {
            break;
        }
    }
    drawn
}

/// A click into the middle of the shown window, then the keys a, b, c.
fn click_and_type(comp: &mut Compositor) {
    let c = comp
        .state
        .windows
        .iter()
        .find(|w| w.mapped)
        .unwrap()
        .content();
    click(
        comp,
        f64::from(c.x) + f64::from(c.w) / 2.0,
        f64::from(c.y) + f64::from(c.h) / 2.0,
    );
    settle(comp, 300);
    for code in [30u16, 48, 46] {
        key(comp, code, true);
        key(comp, code, false);
    }
    settle(comp, 800);
}

fn run(lang: &str, tag: &str, file: Option<PathBuf>) {
    let Some(program) = std::env::var("ULTAR_OFFICE_BIN")
        .ok()
        .filter(|p| !p.is_empty())
    else {
        eprintln!("office_suite: ULTAR_OFFICE_BIN is not set – nothing was checked");
        return;
    };
    let mut comp = compositor(test_config(), &[(1280, 800)]);
    let dir = temp_dir(&format!("office-{tag}"));
    let socket = listen(&mut comp, &dir);
    let mut app = start(&program, &socket, &dir, lang, file.as_deref());

    // The window appears and is drawn.
    assert!(
        pump_until(&mut comp, WAIT, |c| mapped(c) == 1),
        "no window within {WAIT:?}"
    );
    let drawn = wait_drawn(&mut comp);
    shot(&mut comp, &format!("{tag}-1-start"));
    assert!(
        drawn >= 8,
        "the window shows {drawn} colour(s): nothing was drawn"
    );
    assert!(
        app.try_wait().unwrap().is_none(),
        "the program ended by itself"
    );

    // A click and keys reach it and it stays alive and drawn.
    click_and_type(&mut comp);
    shot(&mut comp, &format!("{tag}-2-input"));
    assert!(
        app.try_wait().unwrap().is_none(),
        "the program ended after input"
    );
    assert!(
        colours(&mut comp) >= 8,
        "the window lost its content after input"
    );
    assert_eq!(mapped(&comp), 1);

    let _ = app.kill();
    let _ = app.wait();
    assert!(
        pump_until(&mut comp, WAIT, |c| mapped(c) == 0),
        "the dead program's window stayed"
    );
}

#[test]
fn the_start_window_appears_in_english() {
    run("en_US.UTF-8", "en", None);
}

#[test]
fn the_start_window_appears_in_arabic() {
    run("ar_SY.UTF-8", "ar", None);
}

#[test]
fn a_document_opens_in_its_window() {
    let Some(doc) = std::env::var_os("ULTAR_OFFICE_DOC").map(PathBuf::from) else {
        eprintln!("office_suite: ULTAR_OFFICE_DOC is not set – no document was opened");
        return;
    };
    run("ar_SY.UTF-8", "doc", Some(doc));
}
