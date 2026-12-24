//! Real programs of the Linux area behind the real bridge and compositor, as in their cells:
//! GTK 4 and Qt 6 choose files through the portal (OFFEN-PLAN 9.6d), and a program that knows only
//! X11 gets windows, menus, the keyboard and the clipboard through the cell's own X server (3.21).
//! `ULTAR_LINUX_AREA`: an area built with
//! `TEST_EXTRA="gnome-text-editor featherpad nedit xterm xclip"` (`tools/foreign/linux-e2e.sh`);
//! root, for the view of it. Without it the tests say so. Pictures: `ULTAR_WAYLAND_SHOTS`.

mod common;

use common::area::area;
use common::launcher::{Choice, Launcher};
use common::Harness;
use std::path::{Path, PathBuf};
use std::time::Duration;
use ultar_bus::messages::filepick::Purpose;

const LONG: Duration = Duration::from_secs(60);
const CTRL: u16 = 29;
const SHIFT: u16 = 42;

/// A folder of the person's.
fn person(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("uwl-programs-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn text(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

fn has(area: &str, program: &str) -> bool {
    let there = Path::new(area).join(&program[1..]).exists();
    if !there {
        eprintln!("skipped: {program} is not in the area");
    }
    there
}

/// The keys of a word in the English layout.
fn write(h: &mut Harness, word: &str) {
    const ROWS: [(&str, u16); 3] = [("qwertyuiop", 16), ("asdfghjkl", 30), ("zxcvbnm", 44)];
    for c in word.chars() {
        let key = ROWS
            .iter()
            .find_map(|(row, first)| Some(first + row.find(c)? as u16));
        h.tap(key.unwrap_or(57));
        h.pump(40);
    }
}

fn with(h: &mut Harness, modifiers: &[u16], key: u16) {
    modifiers.iter().for_each(|m| h.key(*m, true));
    h.tap(key);
    modifiers.iter().rev().for_each(|m| h.key(*m, false));
}

/// Pixels that differ from `before`.
fn changed(h: &Harness, before: &[u32]) -> usize {
    let now = h.frame().data();
    now.iter().zip(before).filter(|(a, b)| a != b).count()
}

/// Waits until the program's window is there and has come to rest.
fn window(h: &mut Harness, empty: &[u32], what: &str) {
    let there = h.pump_until(LONG, |h| changed(h, empty) > 60_000);
    h.pump(2500);
    h.shot(what);
    assert!(there, "{what}: no window ({} pixels)", changed(h, empty));
}

/// Opens the person's file with Ctrl+O, writes into it and saves with Ctrl+S; saves as a new one
/// with Ctrl+Shift+S.
fn edits(tag: &str, program: &[&str], state: &[(&str, &str)], several: bool) {
    let Some(area) = area("ULTAR_LINUX_AREA") else {
        return;
    };
    if !has(&area, program[0]) {
        return;
    }
    let dir = person(tag);
    let letter = dir.join("Mein Brief.txt");
    std::fs::write(&letter, "dear reader\n").unwrap();
    let open = match several {
        true => Choice::Files(vec![letter.clone()]),
        false => Choice::File(letter.clone(), true),
    };
    let new = dir.join("Neu.txt");
    let choices = vec![open, Choice::File(new.clone(), true)];
    let (launcher, files) = Launcher::start(choices, true);
    let mut h = Harness::in_area(tag, &area, (program, state), Some(files));
    let empty = h.frame().data().to_vec();
    window(&mut h, &empty, tag);
    with(&mut h, &[CTRL], 24);
    let asked = h.pump_until(LONG, |_| launcher.questions().len() == 1);
    assert!(asked, "{tag}: Ctrl+O asked nobody");
    let purpose = if several { Purpose::Several } else { Purpose::Edit };
    assert_eq!(launcher.questions()[0].0, purpose, "{tag}");
    h.pump(3000);
    h.shot(&format!("{tag}-opened"));
    write(&mut h, "ultar ");
    h.pump(300);
    with(&mut h, &[CTRL], 31);
    let saved = h.pump_until(LONG, |_| text(&letter) == "ultar dear reader\n");
    h.shot(&format!("{tag}-saved"));
    assert!(saved, "{tag}: the person's file has {:?}", text(&letter));
    with(&mut h, &[CTRL, SHIFT], 31);
    let kept = h.pump_until(LONG, |_| text(&new) == "ultar dear reader\n");
    h.shot(&format!("{tag}-new"));
    let questions = launcher.questions();
    assert!(kept, "{tag}: saved as {:?} ({questions:?})", text(&new));
    assert_eq!(questions[1].0, Purpose::Save, "{tag}");
    let _ = std::fs::remove_dir_all(dir);
    println!("{tag}: ALLES OK");
}

#[test]
fn a_gtk_4_program_opens_and_saves_the_files_the_person_chose() {
    edits("gtk4", &["/usr/bin/gnome-text-editor"], &[], false);
}

#[test]
fn a_qt_6_program_opens_and_saves_the_files_the_person_chose() {
    // its own first-start hints would lie over the page
    let state = [(".config/featherpad/fp.conf", "[window]\nnativeDialog=true")];
    let program = ["/usr/bin/featherpad", "--standalone"];
    edits("qt6", &program, &state, true);
}
