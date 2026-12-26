//! What a list item makes of its second line and of its control.

mod common;

use ultar_ui::icon::IconId;
use ultar_ui::tokens::{size, Space, ThemeKind};
use ultar_ui::widgets::{Badge, Button, Label, List, ListItem};
use ultar_ui::Size;

/// The second line of a list item ends in "…"; with `whole` it goes on below, and the item grows by
/// the lines it takes beside its icon and its control (the Store's installed apps on a phone).
#[test]
fn a_list_item_shows_all_of_its_second_line_when_asked() {
    for lang in common::LANGS {
        let mut heights = Vec::new();
        for (width, whole) in [(220.0, false), (220.0, true), (1600.0, true)] {
            let mut ui = common::ui(lang, ThemeKind::Dark, Size::new(width, 400.0));
            let root = ui.root();
            let list = ui.add(root, List::new()).unwrap();
            let item = ListItem::new(Label::key("demo.night"))
                .sublabel(Label::key("demo.card.text"))
                .icon(IconId::Folder);
            let item = if whole { item.whole() } else { item };
            let item = ui.add(list, item).unwrap();
            ui.add(item, Button::new(Label::key("demo.night"))).unwrap();
            ui.layout();
            heights.push(ui.rect(item).unwrap().h);
        }
        let [cut, whole, wide] = heights[..] else {
            panic!("{heights:?}");
        };
        assert!(whole > cut + 2.0 * Space::S16.points(), "{heights:?}");
        assert_eq!(wide, cut, "one line where it has the room");
    }
}

/// Words before the label (when an event takes place) have a column of their own: they break in
/// it, and the item grows with them.
#[test]
fn a_list_item_keeps_a_column_for_words_before_its_label() {
    for lang in common::LANGS {
        let high = |lead: Option<&str>| {
            let mut ui = common::ui(lang, ThemeKind::Dark, Size::new(360.0, 300.0));
            let root = ui.root();
            let list = ui.add(root, List::new()).unwrap();
            let item = ListItem::new(Label::key("demo.night"));
            let item = match lead {
                Some(words) => item.lead(Label::data(words)),
                None => item,
            };
            let item = ui.add(list, item).unwrap();
            ui.layout();
            ui.rect(item).unwrap().h
        };
        assert_eq!(high(Some("10:00–11:30")), high(None), "{lang:?}");
        let long = high(Some("10:00 AM–11:30 AM until the evening"));
        assert!(long > high(None), "{lang:?}: {long}");
    }
}

/// The control of a list item that opens a page stands before its arrow, not on it (the state of
/// an app in the Store on a phone).
#[test]
fn a_list_item_keeps_its_control_off_its_arrow() {
    for lang in common::LANGS {
        let mut ui = common::ui(lang, ThemeKind::Dark, Size::new(360.0, 300.0));
        let root = ui.root();
        let list = ui.add(root, List::new()).unwrap();
        let item = ListItem::new(Label::key("demo.night")).chevron();
        let item = ui.add(list, item).unwrap();
        let state = ui.add(item, Badge::new(Label::key("demo.night"))).unwrap();
        ui.layout();
        let (row, state) = (
            ui.logical_rect(item).unwrap(),
            ui.logical_rect(state).unwrap(),
        );
        let arrow = row.start + row.width - Space::S16.points() - size::ICON_SMALL;
        assert_eq!(state.start + state.width, arrow - Space::S12.points());
    }
}
