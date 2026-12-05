//! Pictures of Ultar Office for looking at its layout (is every word, symbol and control where it belongs?):
//! each document of the tour is opened in a maximized window, then every menu of the menu bar and the context
//! menu are opened and photographed, then the dialogs behind the usual key chords and the side panes. The test itself only checks that the program stays alive and drawn.
//!
//! `ULTAR_OFFICE_BIN=<program or the package's starter> ULTAR_OFFICE_TOUR=<entry>[;<entry>…]
//!  ULTAR_OFFICE_SHOTS=<dir> cargo test -p ultar-compositor --test office_tour`.
//! An entry is `<file or address>[|<x>,<x>,…]`: the document and where its menus' titles are in the maximized
//! window, pixels from the left edge (default: those of a text document). An empty entry is the start window. Without `ULTAR_OFFICE_BIN` it says so and passes (nothing was checked).

mod common;

use common::*;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::Duration;
use ultar_compositor::Compositor;
use ultar_hal::{InputEventKind, PointerButton};
use ultar_surface::proto::OutputId;

const WAIT: Duration = Duration::from_secs(60);
const KEY_ESC: u16 = 1;
/// The menu bar's row, pixels below the top of the window's content.
const MENU_Y: f64 = 50.0;
/// The menus' titles in a text document's window 1280 wide (Arabic words, laid out from the right), pixels from the left.
const MENUS: [f64; 11] = [
    1147.0, 1083.0, 1017.0, 940.0, 853.0, 772.0, 686.0, 600.0, 530.0, 463.0, 380.0,
];

const KEY_CTRL: u16 = 29;
/// Key chords that open a dialog or a bar in every kind of document (Linux key codes).
const CHORDS: [(&str, &[u16]); 6] = [
    ("settings", &[KEY_CTRL, 51]),
    ("find", &[KEY_CTRL, 33]),
    ("replace", &[KEY_CTRL, 35]),
    ("print", &[KEY_CTRL, 25]),
    ("font-or-cells", &[KEY_CTRL, 2]),
    ("link", &[KEY_CTRL, 37]),
];
/// The pane buttons at the far end of the title row (pixels from the left) and the row's height.
const PANES: [(&str, f64); 3] = [("a", 28.0), ("b", 60.0), ("c", 92.0)];
const PANE_Y: f64 = 17.0;

fn mapped(comp: &Compositor) -> usize {
    comp.state.windows.iter().filter(|w| w.mapped).count()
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

fn start(program: &str, socket: &Path, home: &Path, file: &str) -> Child {
    // the language of the session (`ULTAR_OFFICE_TOUR_LANG`: `ar`, the default, or `de`)
    let lang = std::env::var("ULTAR_OFFICE_TOUR_LANG")
        .ok()
        .filter(|l| !l.is_empty())
        .unwrap_or_else(|| "ar".to_owned());
    let mut command = Command::new(program);
    command
        .env_remove("WAYLAND_DISPLAY")
        .env_remove("DISPLAY")
        .env("ULTAR_COMPOSITOR", socket)
        // as the launcher of this system tells an app: the compositor takes pointer shapes
        .env("ULTAR_POINTER_SHAPES", "1")
        .env("ULTAR_APP_ID", "office-suite")
        .env("ULTAR_LANG", &lang)
        .env(
            "LANG",
            if lang == "de" {
                "de_DE.UTF-8"
            } else {
                "ar_SY.UTF-8"
            },
        )
        .env("HOME", home)
        .env("XDG_CONFIG_HOME", home.join("config"))
        .env("XDG_DATA_HOME", home.join("share"))
        .env("XDG_CACHE_HOME", home.join("cache"))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::inherit());
    if !file.is_empty() {
        command.arg(file);
    }
    command.spawn().unwrap()
}

fn content(comp: &Compositor) -> (f64, f64, f64, f64) {
    let c = comp
        .state
        .windows
        .iter()
        .rev()
        .find(|w| w.mapped)
        .unwrap()
        .content();
    (
        f64::from(c.x),
        f64::from(c.y),
        f64::from(c.w),
        f64::from(c.h),
    )
}

fn secondary(comp: &mut Compositor, x: f64, y: f64) {
    move_to(comp, x, y);
    for pressed in [true, false] {
        comp.inject(&[ev(InputEventKind::PointerButton {
            button: PointerButton::Secondary,
            pressed,
        })]);
    }
}

fn escape(comp: &mut Compositor) {
    key(comp, KEY_ESC, true);
    key(comp, KEY_ESC, false);
    settle(comp, 400);
}

/// The dialogs behind the usual key chords, and the panes behind the first buttons of the title row.
fn dialogs_and_panes(comp: &mut Compositor, tag: &str, x: f64, y: f64) {
    // the dialogs behind the usual key chords, and the panes behind the first buttons of the title row
    for (name, chord) in CHORDS {
        for code in chord.iter() {
            key(comp, *code, true);
        }
        for code in chord.iter().rev() {
            key(comp, *code, false);
        }
        settle(comp, 1800);
        shot(comp, &format!("{tag}-4-dialog-{name}"));
        escape(comp);
        escape(comp);
    }
    for (name, left) in PANES {
        click(comp, x + left, y + PANE_Y);
        settle(comp, 1500);
        shot(comp, &format!("{tag}-5-pane-{name}"));
        click(comp, x + left, y + PANE_Y);
        settle(comp, 600);
    }
}

/// The places of the menus of one tour entry (`x,x,…`); empty: the usual [`MENUS`].
fn menu_places(places: &str) -> Vec<f64> {
    match places {
        "" => MENUS.to_vec(),
        list => list
            .split(',')
            .filter_map(|x| x.trim().parse().ok())
            .collect(),
    }
}

#[test]
fn the_tour_of_the_windows() {
    let Some(program) = std::env::var("ULTAR_OFFICE_BIN")
        .ok()
        .filter(|p| !p.is_empty())
    else {
        eprintln!("office_tour: ULTAR_OFFICE_BIN is not set – nothing was checked");
        return;
    };
    let tour = std::env::var("ULTAR_OFFICE_TOUR").unwrap_or_default();
    for (n, entry) in tour.split(';').enumerate() {
        let (file, places) = entry.split_once('|').unwrap_or((entry, ""));
        let menus = menu_places(places);
        let tag = format!("tour-{n}");
        let mut comp = compositor(test_config(), &[(1280, 800)]);
        let dir = temp_dir(&format!("office-{tag}"));
        let socket = listen(&mut comp, &dir);
        let mut app = start(&program, &socket, &dir, file);
        assert!(
            pump_until(&mut comp, WAIT, |c| mapped(c) >= 1),
            "{file}: no window within {WAIT:?}"
        );
        settle(&mut comp, 4000);
        shot(&mut comp, &format!("{tag}-0-window"));
        // maximized: a double click on the title bar
        let (x, y, w, _) = content(&comp);
        click(&mut comp, x + w / 2.0, y - 18.0);
        click(&mut comp, x + w / 2.0, y - 18.0);
        settle(&mut comp, 2500);
        shot(&mut comp, &format!("{tag}-1-maximized"));
        let (x, y, w, h) = content(&comp);
        if !file.is_empty() {
            for (m, left) in menus.iter().enumerate() {
                click(&mut comp, x + left, y + MENU_Y);
                settle(&mut comp, 900);
                shot(&mut comp, &format!("{tag}-2-menu-{m:02}"));
                escape(&mut comp);
            }
            secondary(&mut comp, x + w / 2.0, y + h / 2.0);
            settle(&mut comp, 900);
            shot(&mut comp, &format!("{tag}-3-context"));
            escape(&mut comp);
            dialogs_and_panes(&mut comp, &tag, x, y);
        }
        assert!(
            app.try_wait().unwrap().is_none(),
            "{file}: the program ended during the tour"
        );
        let _ = app.kill();
        let _ = app.wait();
        assert!(
            pump_until(&mut comp, WAIT, |c| mapped(c) == 0),
            "the dead program's window stayed"
        );
    }
}
