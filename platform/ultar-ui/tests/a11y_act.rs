//! The accessibility tree for a reader in another process: numbers for nodes, what is in
//! view, the caret, operating a node, the text of a picture (OFFEN-PLAN 5.2a, 1.5, 1.9).

mod common;

use common::gallery::{file_menu, gallery};
use common::{click, display_settings};
use ultar_ui::event::{Action, ActionKind};
use ultar_ui::geom::Rect;
use ultar_ui::layout::Sizing;
use ultar_ui::tokens::ThemeKind;
use ultar_ui::ui::{A11yNode, NodeId, Role, Ui, MENU_PARTS};
use ultar_ui::widgets::{Label, PictureText, PixelArea, Text, TextField};
use ultar_ui::{Lang, Size};

const SURFACE: Size = Size::new(720.0, 760.0);

/// Operates a node and takes what came of it.
fn press(ui: &mut Ui, id: NodeId, part: Option<usize>) -> Vec<Action> {
    ui.a11y_press(id, part);
    ui.take_actions()
}

fn node(ui: &mut Ui, id: NodeId, part: Option<usize>) -> A11yNode {
    let tree = ui.a11y_tree();
    let found = tree.into_iter().find(|n| n.id == id && n.part == part);
    found.expect("announced")
}

#[test]
fn a_number_names_its_node_as_long_as_it_lives() {
    let mut ui = common::ui(Lang::Ar, ThemeKind::Dark, SURFACE);
    let s = display_settings(&mut ui).unwrap();
    let bits = s.primary.to_bits();
    assert_eq!(ui.node_from_bits(bits), Some(s.primary));
    ui.remove(s.primary).unwrap();
    assert_eq!(ui.node_from_bits(bits), None);
    assert_eq!(ui.node_from_bits(u64::MAX), None);
}

#[test]
fn a_reader_operates_what_a_click_would_and_nothing_else() {
    let mut ui = common::ui(Lang::Ar, ThemeKind::Dark, SURFACE);
    let s = display_settings(&mut ui).unwrap();
    let on = ui.is_on(s.primary).unwrap();
    let actions = press(&mut ui, s.primary, None);
    assert!(actions
        .iter()
        .any(|a| a.node == s.primary && a.kind == ActionKind::Toggled(!on)));
    assert_eq!(ui.is_on(s.primary).unwrap(), !on);
    assert_eq!(ui.hovered(), None, "the pointer never was there");
    ui.set_disabled(s.primary, true).unwrap();
    assert!(press(&mut ui, s.primary, None).is_empty(), "disabled");
    assert_eq!(ui.is_on(s.primary).unwrap(), !on);
    // a select opens, then one of its options is chosen
    press(&mut ui, s.scale, None);
    assert!(ui.is_open(s.scale));
    let options = ui.a11y_tree();
    let options = options.iter().filter(|n| n.role == Role::Option).count();
    assert_eq!(options, 3);
    let actions = press(&mut ui, s.scale, Some(0));
    assert!(actions
        .iter()
        .any(|a| a.node == s.scale && a.kind == ActionKind::Selected(0)));
    assert!(!ui.is_open(s.scale));
    // the focus moves without operating
    assert!(ui.a11y_focus(s.apply));
    assert_eq!(ui.focused(), Some(s.apply));
    assert!(!ui.a11y_focus(ui.root()), "the root takes no focus");
}

#[test]
fn a_menu_command_and_a_tab_are_operated_by_their_part() {
    let mut ui = common::ui(Lang::En, ThemeKind::Dark, Size::new(880.0, 560.0));
    let g = gallery(&mut ui).unwrap();
    ui.layout();
    let actions = press(&mut ui, g.tabs, Some(1));
    assert!(actions
        .iter()
        .any(|a| a.node == g.tabs && a.kind == ActionKind::Selected(1)));
    ui.open_menu(g.menu_button, file_menu()).unwrap();
    let first = MENU_PARTS + 1;
    assert_eq!(
        node(&mut ui, g.menu_button, Some(first)).role,
        Role::MenuItem
    );
    let actions = press(&mut ui, g.menu_button, Some(first));
    assert!(actions.iter().any(|a| a.node == g.menu_button));
    assert_eq!(ui.menu_owner(), None, "the command closed the menu");
}

#[test]
fn what_is_scrolled_away_is_not_in_view_and_can_be_brought_there() {
    let mut ui = common::ui(Lang::Ar, ThemeKind::Dark, Size::new(720.0, 420.0));
    let g = gallery(&mut ui).unwrap();
    let tree = ui.a11y_tree();
    let (seen, away): (Vec<&A11yNode>, Vec<&A11yNode>) =
        tree.iter().partition(|n| ui.a11y_in_view(n));
    assert!(!seen.is_empty() && !away.is_empty());
    let last = away.last().unwrap();
    let (id, part) = (last.id, last.part);
    ui.a11y_show(id, part);
    let actions = ui.take_actions();
    assert!(actions.iter().any(|a| a.node == g.scroll));
    let now = node(&mut ui, id, part);
    assert!(ui.a11y_in_view(&now), "{now:?}");
}

#[test]
fn the_caret_is_told_in_characters_and_never_for_a_password() {
    let mut ui = common::ui(Lang::Ar, ThemeKind::Dark, SURFACE);
    let root = ui.root();
    let name = ui
        .add(root, TextField::new(Label::data("name")).text("مرحبا abc"))
        .unwrap();
    let secret = ui
        .add(
            root,
            TextField::password(Label::data("secret")).text("geheim"),
        )
        .unwrap();
    click(&mut ui, name);
    ui.handle(ultar_ui::event::Event::Key {
        key: ultar_ui::event::Key::End,
        modifiers: ultar_ui::event::Modifiers::NONE,
    });
    let field = node(&mut ui, name, None);
    assert_eq!(ui.a11y_caret(&field), Some((9, 9)));
    let hidden = node(&mut ui, secret, None);
    assert_eq!((ui.a11y_caret(&hidden), hidden.value), (None, None));
}

#[test]
fn a_picture_says_its_lines() {
    let mut ui = common::ui(Lang::Ar, ThemeKind::Dark, SURFACE);
    let root = ui.root();
    let area = ui.add(root, PixelArea::new(Label::data("text"))).unwrap();
    assert_eq!(node(&mut ui, area, None).role, Role::Image);
    let mut text = PictureText::default();
    text.push("السطر الأول", Rect::new(8.0, 0.0, 300.0, 20.0));
    assert_eq!(text.push("  ", Rect::default()), None, "an empty line");
    let line = text.push("second line", Rect::new(8.0, 20.0, 300.0, 20.0));
    text.caret = line.map(|line| (line, 2, 5));
    text.push_cell("12,5", "B3", Rect::new(8.0, 40.0, 80.0, 20.0));
    ui.set_picture_text(area, Some(text)).unwrap();
    ui.focus(area).unwrap();
    let place = ui.rect(area).unwrap();
    let tree = ui.a11y_tree();
    let parts: Vec<&A11yNode> = tree.iter().filter(|n| n.id == area).collect();
    assert_eq!(parts[0].role, Role::Document);
    // (data stands between direction marks in the sentence of the language)
    let plain = |label: &Label| {
        let text = label.resolve(ui.translator()).into_owned();
        text.replace(['\u{2068}', '\u{2069}'], "")
    };
    let says = |n: &A11yNode| plain(n.name.as_ref().unwrap());
    assert_eq!(says(parts[1]), "السطر الأول");
    assert_eq!(
        (says(parts[2]).as_str(), parts[2].role),
        ("second line", Role::Text)
    );
    assert_eq!(parts[2].rect.y, place.y + 20.0);
    assert_eq!(ui.a11y_caret(parts[2]), Some((2, 5)));
    assert_eq!(ui.a11y_caret(parts[1]), None);
    assert!(parts[2].state.focused && !parts[1].state.focused);
    assert_eq!(parts[3].role, Role::Cell);
    assert_eq!(plain(parts[3].description.as_ref().unwrap()), "B3");
    ui.set_picture_text(area, None).unwrap();
    assert_eq!(node(&mut ui, area, None).role, Role::Image);
    let title = ui.add(root, Text::new(Label::data("x")));
    assert!(ui
        .set_picture_text(title.unwrap(), Some(PictureText::default()))
        .is_err());
}

#[test]
fn the_lines_of_a_picture_can_be_pressed() {
    let mut ui = common::ui(Lang::De, ThemeKind::Light, SURFACE);
    let root = ui.root();
    let area = PixelArea::new(Label::data("text"));
    let area = ui.add_sized(root, area, Sizing::grow(1)).unwrap();
    let mut text = PictureText {
        press: true,
        ..PictureText::default()
    };
    for (i, line) in ["Kaffee", "Tee"].into_iter().enumerate() {
        text.push(line, Rect::new(8.0, 20.0 * i as f32, 300.0, 20.0));
    }
    ui.set_picture_text(area, Some(text.clone())).unwrap();
    assert_eq!(node(&mut ui, area, Some(1)).role, Role::Button);
    let pressed = Action {
        node: area,
        kind: ActionKind::Selected(1),
    };
    assert_eq!(press(&mut ui, area, Some(1)), [pressed]);
    // the picture itself is no line, there is no third one, and disabled it is not pressed
    assert!(press(&mut ui, area, None).is_empty());
    assert!(press(&mut ui, area, Some(2)).is_empty());
    ui.set_disabled(area, true).unwrap();
    assert!(press(&mut ui, area, Some(1)).is_empty());
    ui.set_disabled(area, false).unwrap();
    // lines that are only read report nothing
    text.press = false;
    ui.set_picture_text(area, Some(text)).unwrap();
    assert_eq!(node(&mut ui, area, Some(1)).role, Role::Text);
    assert!(press(&mut ui, area, Some(1)).is_empty());
}

#[test]
fn a_text_that_says_how_things_stand_is_a_message() {
    let mut ui = common::ui(Lang::En, ThemeKind::Light, SURFACE);
    let root = ui.root();
    let text = Text::new(Label::data("4 lines"));
    let plain = ui.add(root, text.clone()).unwrap();
    let live = ui.add(root, text.live()).unwrap();
    assert_eq!(node(&mut ui, plain, None).role, Role::Text);
    assert_eq!(node(&mut ui, live, None).role, Role::Status);
}
