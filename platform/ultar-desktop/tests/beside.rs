//! A docked window leaves the other half free (`windows.snap_suggest`, OFFEN-PLAN 11.12, draft
//! board *WindowBeside*): what stands there, what a choice does, and where it stands with two
//! displays.

mod common;

use common::shots::*;
use common::*;
use ultar_desktop::model::beside::Half;
use ultar_desktop::model::Open;
use ultar_desktop::shell::Effect;
use ultar_desktop::view::Target;
use ultar_i18n::Lang;
use ultar_surface::proto::ALL_WORKSPACES;
use ultar_ui::event::Key;
use ultar_ui::geom::Size;
use ultar_ui::tokens::ThemeKind;

const HALF: Half = Half {
    beside: 4,
    corner: (720, 0),
    size: (720, 844),
};

fn world(lang: Lang, theme: ThemeKind) -> Harness {
    let mut h = Harness::new(lang, theme);
    h.shell.d.windows = vec![
        window(3, "org.ultar.files", "Documents", false),
        window(5, "org.ultar.browser", "code-craft.tech", false),
        window(4, "org.ultar.editor", "note.txt", true),
    ];
    h.shell.d.overview.workspaces = Some((0, 2));
    h
}

fn free(h: &mut Harness, half: Half) {
    let out = h.shell.on_free_half(half);
    h.apply(out);
}

#[test]
fn the_other_windows_of_the_workspace_stand_in_the_half_and_one_fills_it() {
    let mut h = world(Lang::De, ThemeKind::Dark);
    h.shell.d.windows[0].workspace = 1;
    free(&mut h, HALF);
    assert_eq!(h.shell.d.open, Open::Beside(HALF));
    assert!(!h.popup_target(&Target::Window(4)), "the docked one itself");
    assert!(!h.popup_target(&Target::Window(3)), "another workspace");
    // the card is in the middle of the half
    let popup = h.popup.as_ref().unwrap();
    let middle = popup.offset.0 as f32 + popup.size.w / 2.0;
    assert!((middle - 1080.0).abs() <= 1.0, "{middle}");
    h.take();
    h.click_popup(Target::Window(5));
    assert_eq!(h.take(), [Effect::Beside(5, 4)]);
    assert_eq!(h.shell.d.open, Open::None);
    // Escape leaves the half free
    h.shell.d.windows[0].workspace = ALL_WORKSPACES;
    free(&mut h, HALF);
    assert!(h.popup_target(&Target::Window(3)));
    h.key_popup(Key::Escape);
    assert_eq!(h.shell.d.open, Open::None);
    assert!(h.take().is_empty());
}

#[test]
fn without_another_window_nothing_is_asked() {
    let mut h = world(Lang::En, ThemeKind::Dark);
    h.shell.d.windows.retain(|w| w.id == 4);
    free(&mut h, HALF);
    assert_eq!(h.shell.d.open, Open::None);
}

#[test]
fn the_card_looks_as_designed() {
    let mut problems = Vec::new();
    for (lang, theme) in VARIANTS {
        let mut h = world(lang, theme);
        free(&mut h, HALF);
        let popup = h.popup.as_mut().unwrap();
        let size = Size::new(720.0, 844.0);
        let mut picture = blank_of(theme, size);
        let at = (popup.offset.0 - 720, 844 + popup.offset.1);
        over(&mut picture, &mut popup.view, popup.size, at);
        check("beside", lang, theme, &picture, &mut problems);
    }
    assert!(problems.is_empty(), "{problems:#?}");
}
