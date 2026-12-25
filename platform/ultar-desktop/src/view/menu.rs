//! Menus of the bar (input language, power, the menu of an app tile) and of the desktop
//! background: a translucent popup with the toolkit's menu (board Menus) opened at its
//! corner.

use super::geometry::{self, Placement};
use super::{new_ui, Look, Target, View};
use ultar_i18n::Translator;
use ultar_ui::geom::{Point, Rect, Size};
use ultar_ui::layout::{Flex, Sizing};
use ultar_ui::tokens::Space;
use ultar_ui::ui::UiError;
use ultar_ui::widgets::Menu;

/// The menu's own size (laid out on a large surface).
fn card_size(menu: &Menu, look: Look, screen: Size, tr: &Translator) -> Result<Size, UiError> {
    let mut probe = new_ui(look, screen, tr)?;
    let root = probe.root();
    let owner = probe.add_sized(root, Flex::row(), Sizing::grow(1))?;
    probe.open_context_menu(owner, Point::new(0.0, 0.0), menu.clone())?;
    let rect = probe.menu_rect(0).ok_or(UiError::InvalidMenu)?;
    Ok(Size::new(rect.w, rect.h))
}

/// How far the submenus of `menu` reach beyond it: the widest and the highest of them.
fn reach(menu: &Menu, look: Look, screen: Size, tr: &Translator) -> Result<Size, UiError> {
    let mut most = Size::new(0.0, 0.0);
    for sub in menu.items.iter().filter_map(|item| item.submenu.as_ref()) {
        let size = card_size(sub, look, screen, tr)?;
        most = Size::new(most.w.max(size.w), most.h.max(size.h));
    }
    Ok(most)
}

/// Builds a menu surface above the bar: `anchor_x` is where the button is (screen points
/// from the left); the menu opens centred above it and keeps a gap to the screen's edges.
pub fn build(
    menu: Menu,
    look: Look,
    screen: Size,
    anchor_x: f32,
    tr: &Translator,
) -> Result<(View, Placement), UiError> {
    let card = card_size(&menu, look, screen, tr)?;
    let edge = Space::S8.points().min(((screen.w - card.w) / 2.0).max(0.0));
    let x = (anchor_x - card.w / 2.0).clamp(edge, (screen.w - card.w - edge).max(edge));
    let y = screen.h - geometry::SHEET_BOTTOM - card.h;
    let card = Rect::new(x, y, card.w, card.h);
    surface(menu, look, screen, (card, card), tr)
}

/// Builds a menu surface at a screen point (the right click on the desktop background):
/// the menu opens beside the pointer towards the end side and below it, and turns to the
/// other side or above it where the screen (above the bar) has no room.
pub fn build_at(
    menu: Menu,
    look: Look,
    screen: Size,
    at: Point,
    tr: &Translator,
) -> Result<(View, Placement), UiError> {
    let card = card_size(&menu, look, screen, tr)?;
    let rtl = look.lang.direction().is_rtl();
    let floor = screen.h - ultar_ui::tokens::size::BAR_HEIGHT;
    let before = at.x - card.w; // physical: left of the pointer
    let after = at.x;
    let x = match (rtl, before >= 0.0, after + card.w <= screen.w) {
        (true, true, _) | (false, true, false) => before,
        _ => after,
    };
    let x = x.clamp(0.0, (screen.w - card.w).max(0.0));
    let y = if at.y + card.h <= floor {
        at.y
    } else {
        at.y - card.h
    };
    let y = y.clamp(0.0, (floor - card.h).max(0.0));
    let card = Rect::new(x, y, card.w, card.h);
    // room for its submenus, at the end side or, where the screen has none there, before it
    let sub = reach(&menu, look, screen, tr)?;
    let (before, after) = (card.x >= sub.w, card.x + card.w + sub.w <= screen.w); // physical
    let start = match (rtl, before, after) {
        (true, true, _) | (false, true, false) => card.x - sub.w,
        _ => card.x,
    };
    let start = start.max(0.0);
    let width = (card.w + sub.w).min(screen.w - start);
    let height = (card.h + sub.h).min((floor - card.y).max(card.h));
    let area = Rect::new(start, card.y, width, height);
    surface(menu, look, screen, (card, area), tr)
}

/// The translucent surface around the menu card at `rect` (screen points) and the `area` its
/// submenus need, with the menu opened at the card's corner.
fn surface(
    menu: Menu,
    look: Look,
    screen: Size,
    (rect, area): (Rect, Rect),
    tr: &Translator,
) -> Result<(View, Placement), UiError> {
    let rtl = look.lang.direction().is_rtl();
    let placement = geometry::place(screen, area, rtl);
    let mut ui = new_ui(look, placement.surface, tr)?;
    ui.set_transparent_background();
    let root = ui.root();
    let owner = ui.add_sized(root, Flex::row(), Sizing::grow(1))?;
    let mut view = View::new(ui);
    view.mark(owner, Target::Menu);
    let left = rect.x - placement.offset.0 as f32; // physical
    let top = rect.y - (placement.offset.1 as f32 + screen.h - ultar_ui::tokens::size::BAR_HEIGHT);
    let at = if rtl {
        Point::new(left + rect.w, top) // physical
    } else {
        Point::new(left, top) // physical
    };
    view.ui.open_context_menu(owner, at, menu)?;
    Ok((view, placement))
}
