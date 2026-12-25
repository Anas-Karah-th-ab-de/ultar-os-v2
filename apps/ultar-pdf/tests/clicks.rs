//! Every button, list and picture of the reader's window, clicked with the pointer through the
//! widget tree the way the window delivers it (`common::send`): each has its effect, none is a
//! dead click. The keys for the same things are in `flow.rs`.

mod common;

use common::*;
use std::time::Duration;
use ultar_i18n::Lang;
use ultar_pdf::app::App;
use ultar_pdf::state::{Fit, Rot};
use ultar_ui::event::{Event, PointerButton};
use ultar_ui::geom::Point;
use ultar_ui::tokens::ThemeKind;
use ultar_ui::ui::{NodeId, Role};
use ultar_ui::widgets::Label;

const LIMIT: Duration = Duration::from_secs(30);

fn opened(test: &str, files: &[&str]) -> App {
    let a = areas(test, files);
    let mut app = reader(Some(DOC), &a, Lang::En, ThemeKind::Dark, WIDE);
    open_and_show(&mut app);
    assert!(pump_until(&mut app, LIMIT, |a| a.doc.text(0).is_some()));
    app.take_out();
    app
}

/// The node of `role` named `name` (a catalog key or a text), as a screen reader finds it.
fn node(app: &mut App, role: Role, name: &Label) -> Option<NodeId> {
    app.ui
        .a11y_tree()
        .into_iter()
        .find(|n| n.role == role && n.name.as_ref() == Some(name))
        .map(|n| n.id)
}

fn button(app: &mut App, key: &str) -> NodeId {
    node(app, Role::Button, &Label::key(key)).unwrap_or_else(|| panic!("no button {key}"))
}

fn enabled(app: &mut App, key: &str) -> bool {
    let id = button(app, key);
    !app.ui
        .a11y_tree()
        .into_iter()
        .any(|n| n.id == id && n.state.disabled)
}

fn click_at(app: &mut App, pos: Point) {
    send(app, Event::PointerMove { pos });
    send(
        app,
        Event::PointerDown {
            pos,
            button: PointerButton::Primary,
        },
    );
    send(
        app,
        Event::PointerUp {
            pos,
            button: PointerButton::Primary,
        },
    );
}

fn click_node(app: &mut App, id: NodeId) {
    app.ui.layout();
    let r = app.ui.rect(id).expect("on screen");
    click_at(app, Point::new(r.x + r.w / 2.0, r.y + r.h / 2.0));
}

fn click(app: &mut App, key: &str) {
    let id = button(app, key);
    click_node(app, id);
}

#[test]
fn the_zoom_fit_and_rotate_buttons_change_the_view() {
    let mut app = opened("clicks-zoom", &["mixed.pdf"]);
    click(&mut app, "pdf.fit_page");
    assert_eq!(app.fit(), Fit::Page);
    click(&mut app, "pdf.fit_width");
    assert_eq!(app.fit(), Fit::Width);
    let width = app.zoom_percent();
    click(&mut app, "pdf.zoom_in");
    let bigger = app.zoom_percent();
    assert!(bigger > width, "{width} → {bigger}");
    click(&mut app, "pdf.zoom_out");
    click(&mut app, "pdf.zoom_out");
    assert!(app.zoom_percent() < bigger);
    assert_eq!(app.rotation(), Rot::None);
    click(&mut app, "pdf.rotate");
    assert_ne!(app.rotation(), Rot::None);
    for _ in 0..3 {
        click(&mut app, "pdf.rotate");
    }
    assert_eq!(app.rotation(), Rot::None, "four quarters are a whole turn");
}

#[test]
fn the_search_buttons_open_step_and_close_the_search() {
    let mut app = opened("clicks-search", &["mixed.pdf"]);
    click(&mut app, "pdf.search");
    assert!(app.search_open());
    type_text(&mut app, "fox");
    assert!(pump_until(&mut app, LIMIT, |a| a.search_done()));
    assert_eq!(app.hit_position(), Some((1, 2)));
    click(&mut app, "pdf.search.next");
    assert_eq!(app.hit_position(), Some((2, 2)));
    assert_eq!(app.current_page(), 1, "the view followed the hit");
    click(&mut app, "pdf.search.prev");
    assert_eq!(app.hit_position(), Some((1, 2)));
    click(&mut app, "pdf.search.close");
    assert!(!app.search_open());
}

#[test]
fn the_panel_tabs_outline_entries_and_thumbnails_go_to_their_page() {
    let mut app = opened("clicks-panel", &["mixed.pdf"]);
    // the outline: its last entry is on page 2
    click(&mut app, "pdf.panel.outline");
    let entry = node(&mut app, Role::ListItem, &Label::data("الصفحة الثانية"));
    let entry = entry.expect("the outline lists the Arabic entry");
    click_node(&mut app, entry);
    assert_eq!(app.current_page(), 1);
    let first = node(&mut app, Role::ListItem, &Label::data("Start")).expect("Start");
    click_node(&mut app, first);
    assert_eq!(app.current_page(), 0);
    // the thumbnails: a click low in the strip reaches the second page
    click(&mut app, "pdf.panel.pages");
    assert!(pump_until(&mut app, LIMIT, |a| a.doc.thumb(1).is_some()));
    let strip = app.panel_area().expect("the thumbnail strip");
    let mut went = false;
    for step in 1..20 {
        let y = strip.y + strip.h * step as f32 / 20.0;
        click_at(&mut app, Point::new(strip.x + strip.w / 2.0, y));
        if app.current_page() == 1 {
            went = true;
            break;
        }
    }
    assert!(went, "a thumbnail of page 2 takes the view there");
}

#[test]
fn open_works_from_the_bar_and_from_the_empty_window_and_cancel_closes() {
    let a = areas("clicks-open", &["mixed.pdf", "plain3.pdf"]);
    let mut app = reader(None, &a, Lang::En, ThemeKind::Dark, WIDE);
    // nothing open: the tools that need a document are off, "Open" is not
    for key in ["pdf.search", "pdf.zoom_in", "pdf.zoom_out", "pdf.rotate"] {
        assert!(!enabled(&mut app, key), "{key} without a document");
    }
    // the big "Open" of the empty window asks (without the bus: the address question)
    let empty_open = app
        .ui
        .a11y_tree()
        .into_iter()
        .filter(|n| n.role == Role::Button && n.name == Some(Label::key("pdf.open")))
        .map(|n| n.id)
        .next_back()
        .expect("the empty window's Open");
    click_node(&mut app, empty_open);
    assert!(app.asking());
    click(&mut app, "pdf.open.cancel");
    assert!(!app.asking());
    // the bar's "Open": type an address and confirm with the button
    click(&mut app, "pdf.open");
    assert!(app.asking());
    let field = node(&mut app, Role::TextField, &Label::key("pdf.open.field")).expect("field");
    app.ui
        .set_text(field, "files://documents/plain3.pdf")
        .expect("type");
    click(&mut app, "pdf.open.ok");
    assert!(!app.asking());
    open_and_show(&mut app);
    assert_eq!(app.page_count(), 3);
    // the recents list in the question opens an earlier file with one click
    click(&mut app, "pdf.open");
    let earlier = node(&mut app, Role::ListItem, &Label::data("plain3.pdf"));
    click_node(&mut app, earlier.expect("plain3.pdf among the recents"));
    assert!(!app.asking());
    open_and_show(&mut app);
    assert!(app.title().starts_with("plain3.pdf"));
}

/// The document is there between the press and the release: the button does what it says.
#[test]
fn a_button_that_is_held_outlives_the_opening_of_the_document() {
    let a = areas("clicks-held", &["mixed.pdf"]);
    let mut app = reader(Some(DOC), &a, Lang::En, ThemeKind::Dark, WIDE);
    let open = button(&mut app, "pdf.open");
    let pos = {
        app.ui.layout();
        app.ui.rect(open).expect("shown").center()
    };
    let button = PointerButton::Primary;
    send(&mut app, Event::PointerMove { pos });
    send(&mut app, Event::PointerDown { pos, button });
    std::thread::sleep(Duration::from_secs(1));
    app.poll().expect("poll");
    send(&mut app, Event::PointerUp { pos, button });
    assert!(app.asking());
    open_and_show(&mut app);
}
