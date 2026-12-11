//! The home screen's widget tree: the brand, the page's name and the status (network, time) at
//! the top, the tiles in rows
//! that share the width, the keys of the remote control at the bottom. Large on purpose: it is
//! read from the sofa, several metres away.

use crate::model::{Home, Tile};
use crate::pairing::{spaced, Page};
use crate::status::Status;
use ultar_ui::layout::{CrossAlign, Flex, MainAlign, Padding, Sizing};
use ultar_ui::paint::TextSpec;
use ultar_ui::text::{Overflow, Weight};
use ultar_ui::tokens::{ColorRole, Space, TypeSize};
use ultar_ui::ui::{NodeId, Ui, UiError};
use ultar_ui::icon::IconId;
use ultar_ui::widgets::{Brick, BrickKind, Button, ButtonVariant, Label, QrCode, Text};

/// The catalog keys the view uses besides the tiles' names.
pub const KEYS: [&str; 16] = [
    "tv.brand",
    "tv.home",
    "tv.hint",
    "tv.empty",
    "tv.online",
    "tv.offline",
    "tv.pair.tile",
    "tv.pair.title",
    "tv.pair.scan",
    "tv.pair.type",
    "tv.pair.qr",
    "tv.pair.done",
    "tv.pair.unavailable",
    "tv.pair.hint",
    "tv.bar.home",
    "tv.bar.back",
];

/// Edge of the pairing QR code in points for a screen `height` points high: half of it,
/// large enough for a phone on the sofa, never larger than the room beside the header.
pub fn qr_edge(height: f32) -> u16 {
    (height / 2.0).clamp(96.0, 480.0) as u16
}

/// Tiles per row for a screen `width` logical points wide (a 16:9 television: four, five on a
/// wide one, three on a small window).
pub fn columns(width: f32) -> usize {
    match width {
        w if w >= 1200.0 => 5,
        w if w >= 720.0 => 4,
        _ => 3,
    }
}

/// The tile's visible name.
fn name(tile: &Tile) -> Label {
    if tile.known {
        Label::key(tile.name_key())
    } else {
        Label::data(&tile.app)
    }
}

/// The top line: the brand, the page's name (`title`), the network and the time.
fn header(ui: &mut Ui, page: NodeId, title: &str, status: &Status) -> Result<(), UiError> {
    let top = Flex::row()
        .main(MainAlign::SpaceBetween)
        .cross(CrossAlign::Center)
        .gap(Space::S16);
    let top = ui.add_sized(page, top, Sizing::AUTO)?;
    // the company logo of KM Code Craft (docs/BRAND.md §3), as on the box's boot screen
    let logo = Brick::new(
        BrickKind::Logo {
            width: 160,
            quiet: false,
        },
        Label::key("tv.brand"),
    );
    ui.add_sized(top, logo, Sizing::AUTO)?;
    let title =
        Text::new(Label::key(title)).spec(TextSpec::new(TypeSize::S28).weight(Weight::Semibold));
    ui.add_sized(top, title, Sizing::grow(1))?;
    let net = if status.online {
        "tv.online"
    } else {
        "tv.offline"
    };
    let net = Text::new(Label::key(net))
        .spec(TextSpec::new(TypeSize::S20))
        .color(ColorRole::TextMuted);
    ui.add_sized(top, net, Sizing::AUTO)?;
    let time = Text::new(Label::data(&status.time))
        .spec(TextSpec::new(TypeSize::S28).weight(Weight::Semibold));
    ui.add_sized(top, time, Sizing::AUTO)?;
    Ok(())
}

/// Builds the home screen into `ui` (cleared first) and puts the focus, with its ring, on the
/// focused tile. Returns the tiles' nodes in the order of `home.tiles`.
pub fn build(ui: &mut Ui, home: &Home, status: &Status) -> Result<Vec<NodeId>, UiError> {
    ui.clear();
    let root = ui.root();
    let page = Flex::column()
        .padding(Padding::symmetric(Space::S48, Space::S32))
        .gap(Space::S24);
    let page = ui.add_sized(root, page, Sizing::grow(1))?;
    header(ui, page, "tv.home", status)?;

    let mut nodes = Vec::with_capacity(home.tiles.len());
    if home.tiles.is_empty() {
        let empty = Text::new(Label::key("tv.empty"))
            .spec(TextSpec::new(TypeSize::S20))
            .color(ColorRole::TextMuted);
        ui.add_sized(page, empty, Sizing::grow(1))?;
    }
    for row in home.tiles.chunks(home.columns) {
        let line = ui.add_sized(page, Flex::row().gap(Space::S24), Sizing::grow(1))?;
        for tile in row {
            let cell = BrickKind::AppCell {
                icon: tile.icon,
                running: 0,
                open: false,
            };
            nodes.push(ui.add_sized(line, Brick::new(cell, name(tile)), Sizing::grow(1))?);
        }
        // a short last row keeps the columns of the rows above
        for _ in row.len()..home.columns {
            ui.add_sized(line, Flex::column(), Sizing::grow(1))?;
        }
    }
    let hint = Text::new(Label::key("tv.hint"))
        .spec(TextSpec::new(TypeSize::S17).overflow(Overflow::Wrap))
        .color(ColorRole::TextMuted);
    ui.add_sized(page, hint, Sizing::AUTO)?;
    if let Some(id) = nodes.get(home.focus) {
        ui.focus_with_ring(*id)?;
    }
    Ok(nodes)
}

/// Height of the bar above the apps (logical points): Home and Back for a pointer (an air
/// mouse) – the remote has its own keys for both.
pub const BAR: u32 = 48;

/// The bar above the apps: Home, then Back, at the start of the line. Returns (home, back).
pub fn build_bar(ui: &mut Ui) -> Result<(NodeId, NodeId), UiError> {
    ui.clear();
    let root = ui.root();
    let row = Flex::row()
        .cross(CrossAlign::Center)
        .padding(Padding::symmetric(Space::S16, Space::S4))
        .gap(Space::S8);
    let row = ui.add_sized(root, row, Sizing::grow(1))?;
    let home = Button::new(Label::key("tv.bar.home"))
        .icon(IconId::Home)
        .variant(ButtonVariant::Quiet);
    let home = ui.add_sized(row, home, Sizing::AUTO)?;
    let back = Button::new(Label::key("tv.bar.back"))
        .icon(IconId::Back)
        .variant(ButtonVariant::Quiet);
    let back = ui.add_sized(row, back, Sizing::AUTO)?;
    Ok((home, back))
}

/// A line of the pairing page.
fn line(ui: &mut Ui, parent: NodeId, label: Label, size: TypeSize) -> Result<NodeId, UiError> {
    let text = Text::new(label).spec(TextSpec::new(size).overflow(Overflow::Wrap));
    ui.add_sized(parent, text, Sizing::AUTO)
}

/// Builds the pairing page into `ui` (cleared first): the QR code beside what to do with it
/// and the code in digits; when a device was paired, its name; when the mesh does not answer,
/// that. The remote's OK and back lead home (the program's keys).
pub fn build_pairing(ui: &mut Ui, shown: &Page, status: &Status) -> Result<(), UiError> {
    ui.clear();
    let root = ui.root();
    let page = Flex::column()
        .padding(Padding::symmetric(Space::S48, Space::S32))
        .gap(Space::S24);
    let page = ui.add_sized(root, page, Sizing::grow(1))?;
    header(ui, page, "tv.pair.title", status)?;
    let body = Flex::row().gap(Space::S48).cross(CrossAlign::Center);
    let body = ui.add_sized(page, body, Sizing::grow(1))?;
    match shown {
        Page::Code { code, link, name } => {
            let edge = qr_edge(ui.size().h);
            if let Ok(qr) = QrCode::new(Label::key("tv.pair.qr"), link.as_bytes()) {
                ui.add_sized(body, qr.edge(edge), Sizing::AUTO)?;
            }
            let words = ui.add_sized(body, Flex::column().gap(Space::S16), Sizing::grow(1))?;
            line(ui, words, Label::key("tv.pair.scan"), TypeSize::S20)?;
            let typed = Label::key_with("tv.pair.type", &[("name", name)]);
            let typed = Text::new(typed)
                .spec(TextSpec::new(TypeSize::S17).overflow(Overflow::Wrap))
                .color(ColorRole::TextMuted);
            ui.add_sized(words, typed, Sizing::AUTO)?;
            let digits = Text::new(Label::data(&spaced(code)))
                .spec(TextSpec::title(TypeSize::S28).weight(Weight::Bold));
            ui.add_sized(words, digits, Sizing::AUTO)?;
        }
        Page::Paired(name) => {
            let done = Label::key_with("tv.pair.done", &[("name", name)]);
            line(ui, body, done, TypeSize::S28)?;
        }
        Page::Unavailable => {
            line(ui, body, Label::key("tv.pair.unavailable"), TypeSize::S20)?;
        }
    }
    let hint = Text::new(Label::key("tv.pair.hint"))
        .spec(TextSpec::new(TypeSize::S17).overflow(Overflow::Wrap))
        .color(ColorRole::TextMuted);
    ui.add_sized(page, hint, Sizing::AUTO)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::tiles_for;
    use ultar_i18n::Lang;
    use ultar_ui::paint::PaintEnv;
    use ultar_ui::tokens::{InputMode, ThemeKind};
    use ultar_ui::Size;

    fn ui(lang: Lang) -> Ui {
        let env = PaintEnv::new(lang, ThemeKind::Dark);
        let tr = crate::i18n::translator(lang).unwrap();
        Ui::new(env, InputMode::Pointer, Size::new(960.0, 540.0), tr).unwrap()
    }

    fn status() -> Status {
        Status {
            time: "18:57".into(),
            online: true,
        }
    }

    #[test]
    fn the_bar_has_home_and_back_in_every_language() {
        for lang in [Lang::Ar, Lang::En, Lang::De] {
            let mut ui = ui(lang);
            let (home, back) = build_bar(&mut ui).unwrap();
            assert_ne!(home, back, "{lang:?}");
        }
    }

    #[test]
    fn every_tile_is_a_node_and_the_focused_one_has_the_focus() {
        let listed = ["browser", "media", "files", "settings", "store", "x.app"].map(String::from);
        let mut home = Home::new(tiles_for(&listed), columns(960.0));
        home.focus = 4;
        for lang in [Lang::Ar, Lang::En, Lang::De] {
            let mut ui = ui(lang);
            let nodes = build(&mut ui, &home, &status()).unwrap();
            assert_eq!(nodes.len(), 7, "YouTube, five apps, x.app");
            assert_eq!(ui.focused(), Some(nodes[4]), "{lang:?}");
        }
    }

    #[test]
    fn an_empty_home_screen_says_so_and_has_no_focus() {
        let mut ui = ui(Lang::Ar);
        let nodes = build(&mut ui, &Home::new(Vec::new(), 4), &Status::default()).unwrap();
        assert!(nodes.is_empty());
        assert_eq!(ui.focused(), None);
    }

    #[test]
    fn the_pairing_page_is_built_in_every_state_and_language() {
        let code = Page::Code {
            code: "042917".into(),
            link: "settings://mesh/pair?device=abcdefghij234567klmn&code=042917".into(),
            name: "Wohnzimmer".into(),
        };
        for lang in [Lang::Ar, Lang::En, Lang::De] {
            for page in [&code, &Page::Paired("Handy".into()), &Page::Unavailable] {
                let mut ui = ui(lang);
                build_pairing(&mut ui, page, &status()).unwrap();
                assert_eq!(ui.focused(), None, "{lang:?} {page:?}");
            }
        }
        // half the screen, readable from the sofa, never below the toolkit's own size
        assert_eq!(qr_edge(540.0), 270);
        assert_eq!(qr_edge(720.0), 360);
        assert_eq!(qr_edge(100.0), 96);
        assert_eq!(qr_edge(2160.0), 480);
    }

    #[test]
    fn the_rows_follow_the_width() {
        assert_eq!(columns(1920.0 / 1.5), 5);
        assert_eq!(columns(960.0), 4);
        assert_eq!(columns(640.0), 3);
    }
}
