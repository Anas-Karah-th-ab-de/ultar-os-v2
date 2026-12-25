//! A Windows program on the real bridge (OFFEN-PLAN 2.19): Wine's Wayland driver of the Linux area
//! against `ultar-wayland` and the real compositor. `tools/foreign/windows-e2e.sh` sets
//! `ULTAR_WINE_AREA` (the area's tree; root, for the view below); without it the test says so.
//!
//! The app's wrapper `ultar-wine-app` runs as an ordinary user in a view of the area made for this
//! test alone (`common::area`). Its cell, its installer and the rest are checked by
//! `ultar-launcher` `tests/foreign_windows_e2e.rs`.

mod common;

use common::area::area;
use common::launcher::{Choice, Launcher};
use common::Harness;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::Duration;
use ultar_bus::messages::filepick::Purpose;

const WHITE: u32 = 0x00FF_FFFF;
/// Wine's own Notepad.
const NOTEPAD: &str = r"C:\windows\system32\notepad.exe";

/// Starts the Windows program at `path` in the area, through the wrapper of such programs, which
/// finds the path in its state as after an installation.
fn windows(name: &str, area: &str, path: &str, files: Option<UnixStream>) -> Harness {
    let wrapper = "/usr/lib/ultar/wine/ultar-wine-app";
    let program = [wrapper, "portable", "program.exe", "Program"];
    let state = [(".ultar-wine/program", path)];
    Harness::in_area(name, area, (&program, &state), files)
}

/// Dark pixels below the title bar: the text of the window.
fn ink(h: &Harness, (x0, y0, x1, y1): (u32, u32, u32, u32)) -> usize {
    let f = h.frame();
    let row = |y: u32| &f.data()[(y * f.width() + x0) as usize..=(y * f.width() + x1) as usize];
    let dark = |p: &&u32| **p & 0xFF < 0x60 && **p >> 8 & 0xFF < 0x60;
    (y0..=y1).map(|y| row(y).iter().filter(dark).count()).sum()
}

#[test]
fn a_windows_program_shows_takes_text_and_closes_on_the_real_bridge() {
    let Some(area) = area("ULTAR_WINE_AREA") else {
        return;
    };
    let mut h = windows("wine", &area, NOTEPAD, None);
    // the first start copies the prefix; the window is Notepad's white page
    let before = h.find(WHITE).0;
    let shown = h.pump_until(Duration::from_secs(120), |h| {
        h.find(WHITE).0 > before + 40_000
    });
    h.pump(1500);
    h.shot("wine-notepad");
    assert!(shown, "Notepad's window ({} white pixels)", h.find(WHITE).0);
    let small = h.find(WHITE).0;
    // Super+Up: the compositor makes it larger, the program follows
    h.key(125, true);
    h.tap(103);
    h.key(125, false);
    let larger = h.pump_until(Duration::from_secs(20), |h| h.find(WHITE).0 > small * 3 / 2);
    h.pump(1000);
    h.shot("wine-notepad-large");
    assert!(larger, "the larger window ({small} -> {})", h.find(WHITE).0);
    let (x, y) = h.spot(WHITE).unwrap();
    h.click(x + 60.0, y + 60.0);
    h.pump(500);
    let page = h.find(WHITE).1.unwrap();
    let empty = ink(&h, page);
    // "ultar": the keys arrive as text
    for code in [22, 38, 20, 30, 19] {
        h.tap(code);
        h.pump(60);
    }
    let typed = h.pump_until(Duration::from_secs(10), |h| ink(h, page) > empty + 60);
    h.shot("wine-notepad-typed");
    assert!(
        typed,
        "the typed text ({empty} -> {} dark pixels)",
        ink(&h, page)
    );
    // Alt+F4: Notepad asks about the text; "No" ends it
    h.key(56, true);
    h.tap(62);
    h.key(56, false);
    h.pump(3000);
    h.shot("wine-notepad-asks");
    assert!(h.alive(), "it asks before it throws the text away");
    h.tap(49);
    let code = h.exit_code(Duration::from_secs(60));
    assert_eq!(code, Some(0), "it ends in order");
    println!("WINE-WAYLAND: ALLES OK");
}

fn text(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

/// OFFEN-PLAN 9.6d: the file dialog of a Windows program is the Files window. Notepad (Wine's own,
/// `GetOpenFileNameW`): Ctrl+O brings the chosen file, what it saves is in the person's file.
#[test]
fn a_windows_program_opens_and_saves_the_file_the_person_chose() {
    let Some(area) = area("ULTAR_WINE_AREA") else {
        return;
    };
    let person = std::env::temp_dir().join(format!("uwl-wine-person-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&person);
    std::fs::create_dir_all(&person).unwrap();
    let letter = person.join("Mein Brief.txt");
    std::fs::write(&letter, "dear reader").unwrap();
    let (launcher, files) = Launcher::start(vec![Choice::File(letter.clone(), true)], true);
    let mut h = windows("wine-file", &area, NOTEPAD, Some(files));
    let shown = h.pump_until(Duration::from_secs(120), |h| h.find(WHITE).0 > 40_000);
    assert!(shown, "Notepad's window");
    h.pump(1500);
    let (x, y) = h.spot(WHITE).unwrap();
    h.click(x + 60.0, y + 60.0);
    let page = h.find(WHITE).1.unwrap();
    let empty = ink(&h, page);
    // Ctrl+O
    h.key(29, true);
    h.tap(24);
    h.key(29, false);
    let read = h.pump_until(Duration::from_secs(20), |h| ink(h, page) > empty + 60);
    h.pump(1000);
    h.shot("wine-notepad-opened");
    assert!(read, "the chosen file ({} dark pixels)", ink(&h, page));
    assert_eq!(launcher.questions(), [(Purpose::Edit, String::new())]);
    // "ultar" at its beginning, Ctrl+S
    for code in [22, 38, 20, 30, 19] {
        h.tap(code);
        h.pump(60);
    }
    h.key(29, true);
    h.tap(31);
    h.key(29, false);
    let saved = h.pump_until(Duration::from_secs(20), |_| {
        text(&letter).contains("ultardear reader")
    });
    h.shot("wine-notepad-saved");
    assert!(saved, "saved into the person's file: {:?}", text(&letter));
    let _ = std::fs::remove_dir_all(person);
    println!("WINE-FILES: ALLES OK");
}

/// Every way comdlg32 has to ask for files, 64 and 32 bit (`tools/foreign/wine/pick/picktest.c`;
/// only in areas built for tests).
#[test]
fn every_file_dialog_of_windows_asks_the_person() {
    let Some(area) = area("ULTAR_WINE_AREA") else {
        return;
    };
    let pick = Path::new(&area).join("usr/lib/ultar/wine/pick");
    if !pick.join("x86_64/picktest.exe").exists() {
        eprintln!("skipped: no picktest.exe in the area");
        return;
    }
    asks_in_every_way(&area, "x86_64", "system32");
    asks_in_every_way(&area, "i386", "syswow64");
    println!("WINE-PICK: ALLES OK");
}

/// The answers for `picktest.exe`, in the order it asks; a name of theirs says nothing in the
/// program's old character set.
fn answers(person: &Path) -> Vec<Choice> {
    let file = |name: &str, text: &str| {
        let path = person.join(name);
        std::fs::write(&path, text).unwrap();
        path
    };
    let (a, b) = (file("a.txt", "first"), file("b c.txt", "second"));
    let arabic = file("رسالة.txt", "a letter");
    vec![
        Choice::File(a.clone(), true),
        Choice::File(arabic, true),
        Choice::Files(vec![a.clone(), b.clone()]),
        Choice::New(person.to_owned()),
        Choice::Nothing,
        Choice::Files(vec![a, b]),
        Choice::New(person.to_owned()),
    ]
}

fn asks_in_every_way(area: &str, bits: &str, system: &str) {
    let name = format!("wine-pick-{bits}");
    let person = std::env::temp_dir().join(format!("uwl-person-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&person);
    std::fs::create_dir_all(&person).unwrap();
    let (launcher, files) = Launcher::start(answers(&person), true);
    let program = format!("/usr/lib/ultar/wine/pick/{bits}/picktest.exe");
    let mut h = windows(&name, area, &program, Some(files));
    let drive = h.home().join(".wine/drive_c");
    let log = drive.join("picktest.txt");
    let ended = h.pump_until(Duration::from_secs(180), |_| {
        text(&log).contains("\nend\n")
    });
    let said = text(&log);
    assert!(ended, "{bits}: {said}");
    let library = drive.join("windows").join(system).join("comdlg32.dll");
    let link = std::fs::read_link(library).unwrap();
    let own = format!("/usr/lib/ultar/wine/pick/{bits}/comdlg32.dll");
    assert_eq!(link, Path::new(&own));
    let (short, rest): (Vec<&str>, Vec<&str>) =
        said.lines().partition(|l| l.starts_with("open-a"));
    assert_eq!(rest.join("\n"), EXPECTED.trim(), "{bits}");
    let short = short.concat();
    assert!(
        short.starts_with(r"open-a C:\ultar\2\") && short.ends_with(": a letter"),
        "{bits}: {short}"
    );
    let names: Vec<String> = launcher.questions().into_iter().map(|q| q.1).collect();
    assert_eq!(
        names,
        ["", "", "", "Rechnung.txt", "", "", "Bericht.txt"]
    );
    assert_eq!(h.exit_code(Duration::from_secs(60)), Some(0), "{bits}");
    // what it saved is in the person's new files
    for new in ["Rechnung.txt", "Bericht.txt"] {
        let kept = text(&person.join(new));
        assert_eq!(kept, "saved by a Windows program", "{bits}");
    }
    let _ = std::fs::remove_dir_all(person);
}

const EXPECTED: &str = r"
open 1 title a.txt name at 11 extension at 13
open C:\ultar\1\a.txt: first
several C:\ultar\3\a.txt: first
several C:\ultar\4\b c.txt: second
save C:\ultar\5\Rechnung.txt: saved by a Windows program
nothing 0 error 0
forwarded b.txt
object C:\ultar\6\a.txt: first
object C:\ultar\7\b c.txt: second
object 2 files 00000000
object-save C:\ultar\8\Bericht.txt: saved by a Windows program
object-save 00000000
end
";
