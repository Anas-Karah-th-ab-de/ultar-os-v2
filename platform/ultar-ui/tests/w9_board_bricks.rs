//! Parts that boards approved on 2026-12-26 ask of the toolkit: the show button beside a password
//! field (Login, LockedOthers, CompactSignIn), the cap of a key (SettingsScreenReader), a badge on
//! a card of a choice (InstallerRepair), the mark of a sheet from the bottom edge (phone boards).
//! Measured on the painted picture, in both writing directions.

mod common;

use common::{center, press, release, ui, LANGS};
use ultar_ui::canvas::Canvas;
use ultar_ui::layout::{CrossAlign, Flex, Padding, Sizing};
use ultar_ui::snapshot::render;
use ultar_ui::tokens::{ColorRole, Space, ThemeKind, DARK};
use ultar_ui::ui::{A11yNode, NodeId, Role, Ui};
use ultar_ui::widgets::{
    Badge, Brick, BrickKind, Dialog, Label, RadioGroup, RadioLayout, TextField, Tone, Widget,
};
use ultar_ui::{Lang, Rect, Size};

const PHONE: Size = Size { w: 360.0, h: 640.0 };

fn k(key: &str) -> Label {
    Label::key(key)
}

fn page(lang: Lang, size: Size) -> Ui {
    let mut ui = ui(lang, ThemeKind::Dark, size);
    ui.set_background(ColorRole::Surface);
    let column = Flex::column().cross(CrossAlign::Start).gap(Space::S16);
    ui.set_root_flex(column.padding(Padding::all(Space::S16)));
    ui
}

/// Whether the point (x, y) of the picture is painted in `role` (±4 per channel).
fn is(canvas: &Canvas, x: f32, y: f32, role: ColorRole) -> bool {
    let at = canvas.pixel(x as i32, y as i32).expect("in the picture");
    let want = DARK.get(role);
    let near = |a: u8, b: u8| a.abs_diff(b) <= 4;
    near(at.r, want.r) && near(at.g, want.g) && near(at.b, want.b)
}

/// How many points of `area` are painted in `role`.
fn inked(canvas: &Canvas, area: Rect, role: ColorRole) -> usize {
    let columns = |y: i32| (area.x as i32..area.right() as i32).map(move |x| (x, y));
    let points = (area.y as i32..area.bottom() as i32).flat_map(columns);
    points
        .filter(|(x, y)| is(canvas, *x as f32, *y as f32, role))
        .count()
}

/// How light the lightest point of `area` is (0 to 765): thin strokes never have their full colour.
fn lightest(canvas: &Canvas, area: Rect) -> u32 {
    let columns = |y: i32| (area.x as i32..area.right() as i32).map(move |x| (x, y));
    let points = (area.y as i32..area.bottom() as i32).flat_map(columns);
    let light = |(x, y)| canvas.pixel(x, y).map(|c| [c.r, c.g, c.b].map(u32::from));
    let light = points.filter_map(light).map(|c| c.iter().sum());
    light.max().unwrap_or(0)
}

fn part(ui: &mut Ui, id: NodeId, n: usize) -> A11yNode {
    let tree = ui.a11y_tree();
    let found = tree.into_iter().find(|a| a.id == id && a.part == Some(n));
    found.expect("the part is announced")
}

fn shows(ui: &Ui, id: NodeId) -> bool {
    matches!(ui.widget(id), Some(Widget::TextField(f)) if f.is_revealed())
}

/// The box ends before the button, in both directions; the button shows only while it is held.
#[test]
fn the_show_button_stands_beside_the_field() {
    for lang in LANGS {
        let mut ui = page(lang, PHONE);
        let root = ui.root();
        let field = || TextField::password(k("demo.password")).labelled();
        let beside = ui
            .add_sized(root, field().eye_beside(), Sizing::width(300.0))
            .unwrap();
        let within = ui.add_sized(root, field(), Sizing::width(300.0)).unwrap();
        ui.layout();
        let (own, plain) = (ui.rect(beside).unwrap(), ui.rect(within).unwrap());
        assert_eq!(
            (own.w, own.h),
            (plain.w, plain.h),
            "{lang:?}: as large as ever"
        );
        let eye = part(&mut ui, beside, 1);
        assert_eq!(eye.name, Some(k("ui.password.show")), "{lang:?}");
        let eye = eye.rect;
        // at the end edge, as high as the box and in line with it (the label is above both)
        let is_rtl = lang == Lang::Ar;
        let end = if is_rtl { own.x } else { own.right() - eye.w };
        assert_eq!((eye.x, eye.bottom()), (end, own.bottom()), "{lang:?}");
        assert!(eye.h < own.h && eye.w == eye.h, "{lang:?}");
        let canvas = render(&mut ui).unwrap();
        let middle = eye.center().y;
        // the box's own edge, eight points before the button; nothing between and around it
        let (edge, gap) = match is_rtl {
            true => (eye.right() + 8.0, eye.right() + 4.0),
            false => (eye.x - 9.0, eye.x - 4.0),
        };
        assert!(
            is(&canvas, edge, middle, ColorRole::ControlBorder),
            "{lang:?}"
        );
        assert!(is(&canvas, gap, middle, ColorRole::Surface), "{lang:?}");
        assert!(
            is(&canvas, eye.center().x, eye.y + 1.0, ColorRole::Surface),
            "{lang:?}"
        );
        // the sign itself is drawn like a button's, not like a hint in the field
        let inner = part(&mut ui, within, 1).rect;
        let inner = Rect::new(inner.x + 2.0, inner.y + 2.0, inner.w - 4.0, inner.h - 4.0);
        let (own_ink, hint) = (lightest(&canvas, eye), lightest(&canvas, inner));
        assert!(own_ink > hint + 60, "{lang:?}: {own_ink}, {hint}");
        // held: shown; let go: dots again
        ui.set_text(beside, "sesame 42").unwrap();
        press(&mut ui, eye.center());
        assert!(shows(&ui, beside), "{lang:?}");
        release(&mut ui, eye.center());
        assert!(!shows(&ui, beside), "{lang:?}");
        // the text ends before the box does, however long it is
        ui.set_text(beside, &"m".repeat(80)).unwrap();
        let canvas = render(&mut ui).unwrap();
        let between = Rect::new(edge.min(gap) + 1.0, eye.y, (edge - gap).abs() - 1.0, eye.h);
        assert_eq!(inked(&canvas, between, ColorRole::Text), 0, "{lang:?}");
    }
}

/// The ring of the keyboard and the edge of an error go around the box, not around the button.
#[test]
fn the_marks_of_a_field_with_the_button_beside_it_are_its_own() {
    for lang in LANGS {
        let mut ui = page(lang, PHONE);
        let root = ui.root();
        let field = TextField::password(k("demo.password")).eye_beside();
        let field = ui.add_sized(root, field, Sizing::width(300.0)).unwrap();
        let eye = part(&mut ui, field, 1).rect;
        ui.set_error(field, Some(k("demo.badge.failed"))).unwrap();
        ui.layout();
        let canvas = render(&mut ui).unwrap();
        let ring = Rect::new(eye.x - 4.0, eye.y, eye.w + 8.0, eye.h);
        assert_eq!(inked(&canvas, ring, ColorRole::Danger), 0, "{lang:?}");
        let own = ui.rect(field).unwrap();
        let line = Rect::new(own.x, own.y, own.w, eye.h);
        assert!(inked(&canvas, line, ColorRole::Danger) > 100, "{lang:?}");
    }
}

/// The names on a key run from left to right in every language, in the edge of a control.
#[test]
fn the_cap_of_a_key_reads_from_left_to_right() {
    for lang in LANGS {
        let mut ui = page(lang, PHONE);
        let root = ui.root();
        // (a sign at the end goes to the other side where the line runs from right to left)
        let cap = Badge::key_cap("MMM + .");
        let cap = ui.add_sized(root, cap, Sizing::width(140.0)).unwrap();
        let word = ui.add(root, Badge::new(Label::data("MMM + ."))).unwrap();
        ui.layout();
        let (at, other) = (ui.rect(cap).unwrap(), ui.rect(word).unwrap());
        assert_eq!(at.h, other.h, "{lang:?}: as high as a badge");
        let canvas = render(&mut ui).unwrap();
        let middle = at.center();
        assert!(
            is(&canvas, middle.x, at.y, ColorRole::ControlBorder),
            "{lang:?}"
        );
        assert!(
            is(&canvas, at.x + 3.0, middle.y, ColorRole::Surface),
            "{lang:?}: no fill"
        );
        let half = |x: f32| {
            inked(
                &canvas,
                Rect::new(x, at.y, at.w / 2.0, at.h),
                ColorRole::Text,
            )
        };
        let (first, last) = (half(at.x), half(middle.x));
        assert!(first > 10 && first > 3 * last, "{lang:?}: {first}, {last}");
        // said as it is written
        let said = ui.a11y_tree().into_iter().find(|n| n.id == cap).unwrap();
        assert_eq!(said.name, Some(Label::data("MMM + .")), "{lang:?}");
    }
}

/// What stands on the card of a choice is seen on it, and heard with it.
#[test]
fn a_badge_on_a_card_is_seen_and_said() {
    for lang in LANGS {
        let mut ui = page(lang, PHONE);
        let root = ui.root();
        let names = vec![
            k("demo.badge.new"),
            k("demo.badge.beta"),
            k("demo.badge.online"),
        ];
        let badge = Badge::new(k("demo.badge.synced")).tone(Tone::Success);
        let plain = RadioGroup::new(k("demo.password"), names)
            .layout(RadioLayout::Cards)
            .detail(0, k("demo.badge.low"))
            .detail(1, k("demo.badge.low"))
            .unavailable(2, k("demo.badge.failed"))
            .selected(0);
        let group = plain.clone().badge(0, badge.with_icon());
        let mut cards = |group: RadioGroup| {
            let group = ui.add_sized(root, group, Sizing::width(320.0)).unwrap();
            (0..3).map(|i| part(&mut ui, group, i)).collect::<Vec<_>>()
        };
        let (card, bare) = (cards(group), cards(plain));
        assert!(card.iter().all(|c| c.role == Role::Radio));
        // 24 points of badge and 4 above it, and only on the card that has one
        let taller = |i: usize| card[i].rect.h - bare[i].rect.h;
        assert_eq!([0, 1, 2].map(taller), [28.0, 0.0, 0.0], "{lang:?}");
        let canvas = render(&mut ui).unwrap();
        let seen = |c: &A11yNode| inked(&canvas, c.rect, ColorRole::Success);
        assert!(seen(&card[0]) > 100 && seen(&card[1]) == 0, "{lang:?}");
        // a screen reader says what the choice does and what the badge says
        let heard = |c: &A11yNode| (c.value.clone(), c.description.clone());
        let low = Some(k("demo.badge.low"));
        assert_eq!(heard(&card[0]), (Some(k("demo.badge.synced")), low.clone()));
        assert_eq!(heard(&card[1]), (None, low));
        assert_eq!(heard(&card[2]), (None, Some(k("demo.badge.failed"))));
    }
}

/// The mark is on a sheet that came from the bottom edge, not on a window's dialog, and nobody has
/// to hear of it.
#[test]
fn a_sheet_from_the_bottom_edge_has_its_mark() {
    let pad = || {
        Flex::column()
            .padding(Padding::all(Space::S24))
            .gap(Space::S12)
    };
    for (size, is_sheet) in [(PHONE, true), (Size::new(1280.0, 800.0), false)] {
        let mut ui = page(Lang::Ar, size);
        let root = ui.root();
        let sheet = Dialog::sheet(k("demo.badge.new")).flex(pad());
        let sheet = ui.add(root, sheet).unwrap();
        let text = ultar_ui::widgets::Text::new(k("demo.badge.beta"));
        ui.add(sheet, text).unwrap();
        ui.open_dialog(sheet).unwrap();
        ui.advance_to(10_000);
        let canvas = render(&mut ui).unwrap();
        let at = ui.rect(sheet).unwrap();
        let mark = Rect::new(at.center().x - 24.0, at.y + 10.0, 48.0, 4.0);
        let drawn = inked(&canvas, mark, ColorRole::ControlBorder);
        assert_eq!(drawn > 150, is_sheet, "{size:?}: {drawn}");
        let beside = Rect::new(mark.x - 20.0, mark.y, 16.0, mark.h);
        assert_eq!(
            inked(&canvas, beside, ColorRole::ControlBorder),
            0,
            "{size:?}"
        );
    }
    let mut ui = page(Lang::Ar, PHONE);
    let root = ui.root();
    let mark = Brick::new(BrickKind::Grip, Label::data(""));
    let mark = ui.add(root, mark).unwrap();
    let at = center(&mut ui, mark);
    let own = ui.rect(mark).unwrap();
    assert_eq!((own.w, own.h), (48.0, 4.0));
    let canvas = render(&mut ui).unwrap();
    assert!(is(&canvas, at.x, at.y, ColorRole::ControlBorder));
    assert!(ui.a11y_tree().iter().all(|n| n.id != mark), "not announced");
    press(&mut ui, at);
    assert!(release(&mut ui, at).actions.is_empty(), "no function");
}
