//! Bricks added for the browser window (apps/ultar-web): the application-supplied picture,
//! region and chip cards, the tab button and the status icon button.

mod common;

use ultar_ui::canvas::Canvas;
use ultar_ui::color::Color;
use ultar_ui::event::Key;
use ultar_ui::geom::PixelRect;
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, Padding, Sizing};
use ultar_ui::tokens::{ColorRole, Space, ThemeKind, LIGHT};
use ultar_ui::ui::{Role, UiError};
use ultar_ui::widgets::{
    BarEdge, Button, ButtonVariant, Card, IconButton, Label, PixelArea, SearchField, TextField,
    Widget,
};
use ultar_ui::{Lang, Size};

/// A colour from its channels (red, green, blue).
fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color::rgb(r, g, b)
}

#[test]
fn a_picture_shows_supplied_pixels_and_only_repaints_what_changed() {
    let mut ui = common::ui(Lang::En, ThemeKind::Light, Size::new(40.0, 30.0));
    let root = ui.root();
    let pic = ui
        .add_sized(root, PixelArea::new(Label::data("page")), Sizing::grow(1))
        .unwrap();
    let canvas = ultar_ui::snapshot::render(&mut ui).unwrap();
    assert_eq!(canvas.pixel(5, 5), Some(LIGHT.get(ColorRole::Surface)));
    assert_eq!(ui.picture_size(pic), None);
    assert!(matches!(
        ui.write_picture(pic, PixelRect::new(0, 0, 1, 1), &[0; 4], 4),
        Err(UiError::WrongWidget { .. })
    ));
    // A 10 × 10 blue frame (BGRX).
    let frame = Canvas::from_bgrx(10, 10, [255, 0, 0, 0].repeat(100)).unwrap();
    ui.set_picture(pic, frame).unwrap();
    assert_eq!(ui.picture_size(pic), Some((10, 10)));
    let canvas = ultar_ui::snapshot::render(&mut ui).unwrap();
    assert_eq!(canvas.pixel(5, 5), Some(rgb(0, 0, 255)));
    assert_eq!(canvas.pixel(20, 5), Some(LIGHT.get(ColorRole::Surface)));
    // Two red pixels written into the frame.
    ui.write_picture(
        pic,
        PixelRect::new(2, 2, 4, 3),
        &[0, 0, 255, 0, 0, 0, 255, 0],
        8,
    )
    .unwrap();
    assert!(ui.needs_paint());
    let canvas = ultar_ui::snapshot::render(&mut ui).unwrap();
    assert_eq!(canvas.pixel(3, 2), Some(rgb(255, 0, 0)));
    assert_eq!(canvas.pixel(4, 2), Some(rgb(0, 0, 255)));
    assert!(ui
        .write_picture(pic, PixelRect::new(0, 0, 4, 4), &[0; 8], 16)
        .is_err());
    ui.clear_picture(pic).unwrap();
    assert_eq!(ui.picture_size(pic), None);
    let node = ui.a11y_node(pic).unwrap();
    assert_eq!(node.role, Role::Image);
    assert!(node.focusable);
    let button = ui.add(root, Button::new(Label::data("x"))).unwrap();
    assert!(ui
        .set_picture(button, Canvas::from_bgrx(1, 1, vec![0; 4]).unwrap())
        .is_err());
}

#[test]
fn region_chip_tab_and_status_bricks() {
    let mut ui = common::ui(Lang::En, ThemeKind::Light, Size::new(400.0, 120.0));
    let root = ui.root();
    let strip = ui
        .add_sized(
            root,
            Card::region(ColorRole::Raised, BarEdge::Bottom).flex(
                Flex::row().cross(CrossAlign::Start).padding(Padding {
                    start: Some(Space::S8),
                    end: None,
                    top: Some(Space::S8),
                    bottom: None,
                }),
            ),
            Sizing::width(400.0).with_height(49.0),
        )
        .unwrap();
    let chip = ui.add(strip, Card::chip(true)).unwrap();
    let mut tab = Button::new(Label::data("Tab"));
    tab.variant = ButtonVariant::Tab(true);
    let tab = ui.add(chip, tab).unwrap();
    let close = ui
        .add(chip, IconButton::new(IconId::Close, Label::data("close")))
        .unwrap();
    let other = ui.add(strip, Card::chip(false)).unwrap();
    let mut plain = Button::new(Label::data("Other"));
    plain.variant = ButtonVariant::Tab(false);
    let plain = ui.add(other, plain).unwrap();
    let status = ui
        .add(
            strip,
            IconButton::new(IconId::Block, Label::data("p"))
                .status(IconId::Check, ColorRole::Success),
        )
        .unwrap();
    ui.layout();
    assert_eq!(ui.rect(status).unwrap().w, 52.0);
    assert_eq!(ui.rect(close).unwrap().x, ui.rect(tab).unwrap().right()); // physical
    let canvas = ultar_ui::snapshot::render(&mut ui).unwrap();
    assert_eq!(canvas.pixel(399, 10), Some(LIGHT.get(ColorRole::Raised)));
    assert_eq!(canvas.pixel(399, 48), Some(LIGHT.get(ColorRole::Line)));
    let c = ui.rect(chip).unwrap();
    assert_eq!(
        canvas.pixel(c.x as i32 + 4, c.y as i32 + 4),
        Some(LIGHT.get(ColorRole::Surface))
    );
    assert_eq!(
        canvas.pixel(c.x as i32 + 16, c.y as i32),
        Some(LIGHT.get(ColorRole::ControlBorder))
    );
    let o = ui.rect(other).unwrap();
    assert_eq!(
        canvas.pixel(o.x as i32 + 4, o.y as i32 + 4),
        Some(LIGHT.get(ColorRole::Raised))
    );
    let shown = ui.a11y_node(tab).unwrap();
    assert_eq!((shown.role, shown.state.selected), (Role::Tab, Some(true)));
    assert_eq!(ui.a11y_node(plain).unwrap().state.selected, Some(false));
}

#[test]
fn a_shown_tab_is_semibold() {
    let mut ui = common::ui(Lang::En, ThemeKind::Light, Size::new(400.0, 120.0));
    let root = ui.root();
    let row = ui.add(root, Flex::row()).unwrap();
    let mut regular = Button::new(Label::data("Other"));
    regular.variant = ButtonVariant::Tab(false);
    let plain = ui.add(row, regular).unwrap();
    // The chosen tab's label is semibold, so it is wider than the same label regular.
    let mut same = Button::new(Label::data("Other"));
    same.variant = ButtonVariant::Tab(true);
    let bold = ui.add(row, same).unwrap();
    ui.layout();
    assert!(ui.rect(bold).unwrap().w > ui.rect(plain).unwrap().w);
}

/// A window that shares its room among the names of its tabs asks how much each one needs.
#[test]
fn a_button_says_how_wide_its_name_is_whatever_width_it_was_given() {
    for (lang, name) in [(Lang::De, "Bücherei"), (Lang::Ar, "مكتبة المدينة")] {
        let mut ui = common::ui(lang, ThemeKind::Light, Size::new(600.0, 60.0));
        let root = ui.root();
        let row = ui.add(root, Flex::row()).unwrap();
        let button = || Button::new(Label::data(name));
        let free = ui.add(row, button()).unwrap();
        let narrow = ui.add_sized(row, button(), Sizing::width(64.0)).unwrap();
        ui.layout();
        let wide = ui.button_width(free).unwrap();
        assert_eq!(ui.rect(free).unwrap().w, wide, "{name}");
        assert_eq!(ui.rect(narrow).unwrap().w, 64.0, "{name}");
        assert_eq!(ui.button_width(narrow).unwrap(), wide, "{name}");
        let not_a_button = ui.button_width(row);
        assert!(matches!(not_a_button, Err(UiError::WrongWidget { .. })));
    }
}

/// Of a web site that is too long its end counts: whoever owns that owns the rest.
#[test]
fn a_name_too_long_for_a_field_keeps_its_end_and_says_so() {
    let label = || Label::data("Adresse");
    let kinds: [Widget; 2] = [
        TextField::new(label()).into(),
        SearchField::new(label()).into(),
    ];
    let sites = [
        "anmeldung.ihre-bank.beispiel.example",
        "دخول.العملاء.مصرف.المدينة.مثال.إختبار",
    ];
    for site in sites {
        for (lang, kind) in [Lang::Ar, Lang::De].into_iter().zip(kinds.clone()) {
            let mut ui = common::ui(lang, ThemeKind::Light, Size::new(400.0, 90.0));
            let row = ui.add(ui.root(), Flex::row()).unwrap();
            let field = ui.add_sized(row, kind, Sizing::width(180.0)).unwrap();
            let mut fitting = |before: &str, text: &str| {
                let shown = ui.fitting_end(field, before, text);
                shown.unwrap()
            };
            assert_eq!(fitting("", "a.example"), "a.example");
            assert_eq!(fitting("a.", "example"), "a.example");
            let shown = fitting("", site);
            let end = shown.strip_prefix('…').expect("it says so");
            let missing = site.strip_suffix(end).expect("the end of the site");
            assert!(!end.is_empty() && !missing.is_empty(), "{shown}");
            // it fits, and with one more letter it would not
            assert_eq!(fitting("", &shown), shown);
            let letter = missing.chars().last().unwrap();
            let longer = format!("…{letter}{end}");
            assert_ne!(fitting("", &longer), longer);
            // what is to stay before it stays, at the cost of the name
            let shown = fitting("http://", site);
            let less = shown.strip_prefix("http://…").expect("it stays");
            assert!(end.ends_with(less) && less.len() < end.len(), "{shown}");
            ui.set_sizing(field, Sizing::width(8.0)).unwrap();
            assert_eq!(ui.fitting_end(field, "", site).unwrap(), "…");
        }
    }
}

/// A field that holds more than it can show, and nobody types in it: what stands at the caret
/// is in view.
#[test]
fn a_field_shows_the_place_the_program_says() {
    let picture = |end: &str, caret: Option<usize>| {
        let mut ui = common::ui(Lang::De, ThemeKind::Light, Size::new(200.0, 90.0));
        let root = ui.root();
        let long = format!("https://ein.example/{}{end}", "pfad/".repeat(20));
        let field = TextField::new(Label::data("Adresse")).text(&long);
        let field = ui.add(root, field).unwrap();
        if let Some(caret) = caret {
            ui.set_caret(field, caret).unwrap();
        }
        let canvas = ultar_ui::snapshot::render(&mut ui).unwrap();
        canvas.data().to_vec()
    };
    assert_ne!(picture("eins", None), picture("zwei", None), "the end");
    let site = "https://ein.example".len();
    assert_eq!(picture("eins", Some(site)), picture("zwei", Some(site)));
    assert_ne!(picture("eins", Some(site)), picture("eins", None));
    // what is typed next goes there, and nothing that was marked is lost with it
    let mut ui = common::ui(Lang::De, ThemeKind::Light, Size::new(200.0, 90.0));
    let root = ui.root();
    let field = TextField::new(Label::data("Adresse")).text("ä.example");
    let field = ui.add(root, field).unwrap();
    ui.focus(field).unwrap();
    // (within a letter: before it)
    ui.set_caret(field, 1).unwrap();
    common::key(&mut ui, Key::Char('b'));
    assert_eq!(ui.text(field).unwrap(), "bä.example");
    ui.set_caret(field, usize::MAX).unwrap();
    common::key(&mut ui, Key::Char('/'));
    assert_eq!(ui.text(field).unwrap(), "bä.example/");
    assert!(ui.set_caret(root, 0).is_err());
}
