//! Real GTK 4 and Qt 6 programs of the Linux area behind the real bridge and compositor, as in
//! their cells: they choose files through the portal (OFFEN-PLAN 9.6d). `ULTAR_LINUX_AREA`: an
//! area built with `TEST_EXTRA="gnome-text-editor featherpad"` (`tools/foreign/linux-e2e.sh`);
//! root, for the view of it. Without it the tests say so. Pictures: `ULTAR_WAYLAND_SHOTS`.

mod common;

use common::area::area_with;
use common::hand::{CTRL, LONG, SHIFT};
use common::launcher::{Choice, Launcher};
use common::Harness;
use std::path::{Path, PathBuf};
use ultar_bus::messages::filepick::Purpose;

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

/// Opens the person's file with Ctrl+O, writes into it and saves with Ctrl+S; saves as a new one
/// with Ctrl+Shift+S.
fn edits(tag: &str, program: &[&str], state: &[(&str, &str)], several: bool) {
    let Some(area) = area_with(program[0]) else {
        return;
    };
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
    h.first_window(&empty, tag);
    h.with(&[CTRL], 24);
    let asked = h.pump_until(LONG, |_| launcher.questions().len() == 1);
    assert!(asked, "{tag}: Ctrl+O asked nobody");
    let purpose = if several { Purpose::Several } else { Purpose::Edit };
    assert_eq!(launcher.questions()[0].0, purpose, "{tag}");
    h.pump(3000);
    h.shot(&format!("{tag}-opened"));
    h.write("ultar ");
    h.pump(300);
    h.with(&[CTRL], 31);
    let saved = h.pump_until(LONG, |_| text(&letter) == "ultar dear reader\n");
    h.shot(&format!("{tag}-saved"));
    assert!(saved, "{tag}: the person's file has {:?}", text(&letter));
    h.with(&[CTRL, SHIFT], 31);
    let kept = h.pump_until(LONG, |_| text(&new) == "ultar dear reader\n");
    h.shot(&format!("{tag}-new"));
    let questions = launcher.questions();
    assert!(kept, "{tag}: saved as {:?} ({questions:?})", text(&new));
    assert_eq!(questions[1].0, Purpose::Save, "{tag}");
    let _ = std::fs::remove_dir_all(dir);
    println!("LINUX-{}: ALLES OK", tag.to_uppercase());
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
