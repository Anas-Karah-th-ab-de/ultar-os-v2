//! Style "Ultar Klar" (UI plan §3, P2): the findings it closes, each first as a failing test.
//! N6: a disabled switch was the "on" switch at 40 % – a yellow track nobody read as "off
//! limits". B9: app tiles were monochrome outlines instead of the coloured app family.
mod common;

use ultar_ui::canvas::{Canvas, PixelFormat};
use ultar_ui::icon::IconId;
use ultar_ui::tokens::{ColorRole, ThemeKind, DARK, LIGHT};
use ultar_ui::widgets::{Brick, BrickKind, Label, Switch};
use ultar_ui::{Color, Lang, Size};

const S: Size = Size::new(200.0, 120.0);

/// The pixels of a switch painted in `state` (on/off, disabled or not).
fn switch_pixels(theme: ThemeKind, on: bool, disabled: bool) -> Vec<Color> {
    let mut ui = common::ui(Lang::En, theme, S);
    let root = ui.root();
    let sw = ui
        .add(root, Switch::new(Label::key("demo.night"), on))
        .unwrap();
    ui.set_disabled(sw, disabled).unwrap();
    let mut canvas = Canvas::new(200, 120, PixelFormat::Rgba8).unwrap();
    ui.paint_all(&mut canvas);
    let r = ui.rect(sw).unwrap();
    let mut out = Vec::new();
    for y in r.y as i32..r.bottom() as i32 {
        for x in r.x as i32..r.right() as i32 {
            out.extend(canvas.pixel(x, y));
        }
    }
    out
}

/// A colour with a clear gold tint (red well above blue): the accent in either theme, also
/// blended at the disabled opacity over the ground.
fn goldish(c: Color) -> bool {
    i32::from(c.r) - i32::from(c.b) > 40
}

#[test]
fn n6_a_disabled_switch_never_shows_the_accent() {
    for theme in ThemeKind::ALL {
        assert!(
            switch_pixels(theme, true, false).into_iter().any(goldish),
            "{theme:?}: an enabled 'on' switch is gold"
        );
        for on in [true, false] {
            assert!(
                !switch_pixels(theme, on, true).into_iter().any(goldish),
                "{theme:?} on={on}: a disabled switch has a neutral track"
            );
        }
        // The state stays readable: the knob of a disabled switch still sits at its side.
        assert_ne!(
            switch_pixels(theme, true, true),
            switch_pixels(theme, false, true),
            "{theme:?}: disabled on and off look different"
        );
    }
}

#[test]
fn n6_a_disabled_switch_shows_its_lock() {
    // The lock sign is drawn in `text_muted`: the enabled switch has no pixel of it.
    for (theme, palette) in [(ThemeKind::Dark, DARK), (ThemeKind::Light, LIGHT)] {
        let muted = palette.get(ColorRole::TextMuted);
        assert!(!switch_pixels(theme, false, false).contains(&muted));
        assert!(
            switch_pixels(theme, false, true).contains(&muted),
            "{theme:?}: the lock of a disabled switch"
        );
    }
}

#[test]
fn b9_an_app_tile_has_the_colour_of_its_group() {
    for (icon, role) in [
        (IconId::Browser, ColorRole::AppInternet),
        (IconId::Gear, ColorRole::AppSystem),
        (IconId::Terminal, ColorRole::AppTools),
        (IconId::Firefox, ColorRole::AppForeign),
    ] {
        let mut ui = common::ui(Lang::Ar, ThemeKind::Dark, S);
        let root = ui.root();
        let kind = BrickKind::Tile {
            icon,
            running: 1,
            active: false,
        };
        let tile = ui.add(root, Brick::new(kind, Label::data("app"))).unwrap();
        let mut canvas = Canvas::new(200, 120, PixelFormat::Rgba8).unwrap();
        ui.paint_all(&mut canvas);
        let c = ui.rect(tile).unwrap().center();
        // Just above the middle: inside the square, beside the sign's strokes.
        let fill = DARK.get(role);
        let hit = (-6..=6)
            .flat_map(|dx| (-6..=6).map(move |dy| (dx, dy)))
            .any(|(dx, dy)| canvas.pixel(c.x as i32 + dx, c.y as i32 + dy) == Some(fill));
        assert!(hit, "{icon:?}: tile in {role:?}");
    }
}
