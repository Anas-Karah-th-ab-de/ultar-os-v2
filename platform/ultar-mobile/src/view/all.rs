//! "All apps" (every installed app by name, also those in the favourites row and in folders)
//! and an open folder (its name to change, its apps; a long press takes one out). Both are
//! sheets over the home screen, as the search is: back at the top, the cells below.

use super::home::{folder_label, menu_rows, small_wrap, Place};
use super::{app_name, Builder};
use crate::click::Click;
use crate::model::home::NAME_LIMIT;
use crate::model::Mobile;
use ultar_ui::icon::IconId;
use ultar_ui::layout::{CrossAlign, Flex, Padding, Sizing};
use ultar_ui::paint::TextSpec;
use ultar_ui::text::Weight;
use ultar_ui::tokens::{Space, TypeSize};
use ultar_ui::ui::{NodeId, UiError};
use ultar_ui::widgets::{IconButton, Label, Scroll, Text, TextField};

/// The column of a sheet with back and a title (or the folder's name field).
fn sheet(b: &mut Builder<'_>, root: NodeId) -> Result<(NodeId, NodeId), UiError> {
    let main = Flex::column()
        .gap(Space::S16)
        .padding(Padding::symmetric(Space::S16, Space::S8));
    let main = b.flex(root, main, Sizing::grow(1))?;
    let head = b.flex(
        main,
        Flex::row().gap(Space::S8).cross(CrossAlign::Center),
        Sizing::AUTO,
    )?;
    let back = IconButton::new(IconId::Back, Label::key("mobile.nav.back"));
    b.click(head, back, Sizing::AUTO, Click::Back)?;
    Ok((main, head))
}

/// Every installed app, by name.
pub fn apps(b: &mut Builder<'_>, root: NodeId, m: &Mobile) -> Result<(), UiError> {
    let (main, head) = sheet(b, root)?;
    let title = Text::new(Label::key("mobile.apps.all"))
        .spec(TextSpec::title(TypeSize::S20).weight(Weight::Semibold));
    b.add(head, title, Sizing::grow(1))?;
    let ui: &ultar_ui::ui::Ui = b.ui;
    let all = m.all_apps(|a| app_name(a, ui));
    let scroll = Scroll::new().name(Label::key("mobile.apps.all"));
    let scroll = b.add(main, scroll, Sizing::grow(1))?;
    let list = b.flex(scroll, Flex::column().gap(Space::S8), Sizing::AUTO)?;
    menu_rows(b, list, &all, m, Place::List)?;
    Ok(())
}

/// The open folder: its name (changed in place) and its apps.
pub fn folder(b: &mut Builder<'_>, root: NodeId, m: &Mobile) -> Result<(), UiError> {
    let (main, head) = sheet(b, root)?;
    let Some(f) = m
        .launcher
        .folder
        .and_then(|id| m.launcher.layout.folder(id))
    else {
        return Ok(());
    };
    let name = TextField::new(folder_label(f))
        .placeholder(folder_label(f))
        .max_len(NAME_LIMIT)
        .text(&f.name);
    let field = b.add(head, name, Sizing::grow(1))?;
    b.built.folder_name = Some(field);
    let apps = m.folder_apps(f.id);
    menu_rows(b, main, &apps, m, Place::Folder)?;
    b.add(
        main,
        small_wrap(Label::key("mobile.folder.hint")),
        Sizing::AUTO,
    )?;
    b.spacer(main)?;
    Ok(())
}
