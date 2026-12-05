//! Reference pictures of the signs of the system in the shell (UI plan §3.3): the bar with
//! the recording tile and the shield with its dot, the list "who records", and the lock
//! screen with "Encrypted · start chain checked" – Arabic and English, dark and light.
//! `ULTAR_UPDATE_SNAPSHOTS=1` writes the references.

mod common;

use common::shots::*;
use common::*;
use ultar_bus::messages::audio::MicState;
use ultar_bus::messages::sensor::CameraUse;
use ultar_desktop::lock::{view, LockState};
use ultar_desktop::model::Open;
use ultar_desktop::shell::Outcome;
use ultar_desktop::view::Look;
use ultar_ui::geom::Size;

#[test]
fn the_signs_look_as_designed() {
    let mut problems = Vec::new();
    for (lang, theme) in VARIANTS {
        let mut d = board_desktop(lang, theme);
        d.windows
            .push(window(77, "foreign.apk-scan", "WhatsApp", false));
        d.svc.signs.set_camera(CameraUse::of(["foreign.apk-scan"]));
        d.svc.signs.mic = MicState {
            in_use: true,
            users: vec!["app.files".into()],
        };
        d.svc.signs.unsigned = Some(true);
        let mut h = Harness::with(d, lang, theme);
        let bar_size = Size::new(SCREEN.w, 56.0);
        let mut bar = blank_of(theme, bar_size);
        over(&mut bar, &mut h.bar, bar_size, (0, 0));
        check("bar-signs", lang, theme, &bar, &mut problems);

        h.shell.d.open = Open::SignsMenu;
        h.apply(Outcome::surfaces());
        let mut screen = blank_of(theme, SCREEN);
        let top = (SCREEN.h - 56.0) as i32;
        over(&mut screen, &mut h.bar, bar_size, (0, top));
        if let Some(p) = &mut h.popup {
            let size = p.size;
            let at = (p.offset.0, top + p.offset.1);
            over(&mut screen, &mut p.view, size, at);
        }
        check("signs-menu", lang, theme, &screen, &mut problems);

        let tr = ultar_desktop::i18n::translator(lang).unwrap();
        let mut s = LockState::default();
        s.locked();
        s.svc.secured = true;
        let mut v = view::build(&s, (0, None), Look::new(lang, theme), SCREEN, &tr)
            .unwrap()
            .unwrap();
        let mut lock = blank_of(theme, SCREEN);
        over(&mut lock, &mut v, SCREEN, (0, 0));
        check("lock-secured", lang, theme, &lock, &mut problems);
        // with the developer access on as well (OFFEN-PLAN 7.6)
        s.svc.ssh = true;
        let mut v = view::build(&s, (0, None), Look::new(lang, theme), SCREEN, &tr)
            .unwrap()
            .unwrap();
        let mut lock = blank_of(theme, SCREEN);
        over(&mut lock, &mut v, SCREEN, (0, 0));
        check("lock-ssh", lang, theme, &lock, &mut problems);
    }
    assert!(problems.is_empty(), "{problems:#?}");
}
