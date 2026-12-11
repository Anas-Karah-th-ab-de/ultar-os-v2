//! The home screen's widget tree: the brand, the page's name and the status (network, time) at
//! the top, the tiles in rows
//! that share the width, the keys of the remote control at the bottom. Large on purpose: it is
//! read from the sofa, several metres away.

use crate::model::{Home, Tile};
use crate::status::Status;
use ultar_ui::layout::{CrossAlign, Flex, MainAlign, Padding, Sizing};
use ultar_ui::paint::TextSpec;
use ultar_ui::text::{Overflow, Weight};
use ultar_ui::tokens::{ColorRole, Space, TypeSize};
use ultar_ui::ui::{NodeId, Ui, UiError};
use ultar_ui::widgets::{Brick, BrickKind, Label, Text};

/// The catalog keys the view uses besides the tiles' names.
pub const KEYS: [&str; 6] = [
    "tv.brand",
    "tv.home",
    "tv.hint",
    "tv.empty",
    "tv.online",
    "tv.offline",
];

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

/// The top line: the brand, the page's name, the network and the time.
fn header(ui: &mut Ui, page: NodeId, status: &Status) -> Result<(), UiError> {
    let top = Flex::row()
        .main(MainAlign::SpaceBetween)
        .cross(CrossAlign::Center)
        .gap(Space::S16);
    let top = ui.add_sized(page, top, Sizing::AUTO)?;
    let mark = Brick::new(BrickKind::Mark { points: 48 }, Label::key("tv.brand"));
    ui.add_sized(top, mark, Sizing::AUTO)?;
    let title = Text::new(Label::key("tv.home"))
        .spec(TextSpec::new(TypeSize::S28).weight(Weight::Semibold));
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
    header(ui, page, status)?;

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
    fn every_tile_is_a_node_and_the_focused_one_has_the_focus() {
        let listed = ["browser", "media", "files", "settings", "store", "x.app"].map(String::from);
        let mut home = Home::new(tiles_for(&listed), columns(960.0));
        home.focus = 4;
        for lang in [Lang::Ar, Lang::En, Lang::De] {
            let mut ui = ui(lang);
            let nodes = build(&mut ui, &home, &status()).unwrap();
            assert_eq!(nodes.len(), 6);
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
    fn the_rows_follow_the_width() {
        assert_eq!(columns(1920.0 / 1.5), 5);
        assert_eq!(columns(960.0), 4);
        assert_eq!(columns(640.0), 3);
    }
}
