//! A Windows program on the real bridge (OFFEN-PLAN 2.19): Wine's Wayland driver of the Linux area
//! against `ultar-wayland` and the real compositor. `tools/foreign/windows-e2e.sh` sets
//! `ULTAR_WINE_AREA` (the area's tree; root, for the view below); without it the test says so.
//!
//! The app's wrapper `ultar-wine-app` runs as an ordinary user in a view of the area made for this
//! test alone (own mounts, gone with it): the area read-only, `/tmp` and `/dev` fresh. Its cell, its
//! installer and the rest are checked by `ultar-launcher` `tests/foreign_windows_e2e.rs`.

mod common;

use common::Harness;
use std::time::Duration;

const WHITE: u32 = 0x00FF_FFFF;

/// `$1`: the area, `$2`: the bridge's runtime directory.
const VIEW: &str = r#"
set -e
mount --make-rprivate /
mount --bind "$1" "$1"
mount --bind "$2" "$1/run"
mount -t tmpfs -o mode=1777 none "$1/tmp"
mount -t tmpfs none "$1/dev"
for n in null zero full random urandom; do : >"$1/dev/$n"; mount --bind /dev/$n "$1/dev/$n"; done
mount -t proc proc "$1/proc"
mount -o remount,bind,ro "$1"
chown -R 20000:20000 "$2"
mkdir -p "$1/tmp/home/.ultar-wine"
printf '%s\n' 'C:\windows\system32\notepad.exe' >"$1/tmp/home/.ultar-wine/program"
chown -R 20000:20000 "$1/tmp/home"
exec chroot --userspec=20000:20000 "$1" /usr/bin/env -i PATH=/usr/bin:/bin HOME=/tmp/home \
  WINEDEBUG="${ULTAR_WINE_LOG:-err+all,fixme-all}" XDG_RUNTIME_DIR=/run WAYLAND_DISPLAY=wayland-0 LANG=en_US.UTF-8 \
  /usr/lib/ultar/wine/ultar-wine-app portable notepad.exe Notepad
"#;

/// Dark pixels below the title bar: the text of the window.
fn ink(h: &Harness, (x0, y0, x1, y1): (u32, u32, u32, u32)) -> usize {
    let f = h.frame();
    let row = |y: u32| &f.data()[(y * f.width() + x0) as usize..=(y * f.width() + x1) as usize];
    let dark = |p: &&u32| **p & 0xFF < 0x60 && **p >> 8 & 0xFF < 0x60;
    (y0..=y1).map(|y| row(y).iter().filter(dark).count()).sum()
}

#[test]
fn a_windows_program_shows_takes_text_and_closes_on_the_real_bridge() {
    let Ok(area) = std::env::var("ULTAR_WINE_AREA") else {
        eprintln!("skipped: ULTAR_WINE_AREA not set");
        return;
    };
    assert!(rustix::process::getuid().is_root(), "the view needs root");
    let run = std::env::temp_dir().join(format!("uwl-wine-{}", std::process::id()));
    let run = run.join("run").display().to_string();
    let view = [
        "unshare",
        "--mount",
        "--pid",
        "--fork",
        "--kill-child",
        "sh",
        "-c",
        VIEW,
        "view",
    ];
    let program: Vec<&str> = view.into_iter().chain([area.as_str(), &run]).collect();
    let mut h = Harness::start_english("wine", &program, &[]);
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
