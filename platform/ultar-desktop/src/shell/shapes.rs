//! The shell's other shape (DESKTOP-SPEC §11): the desktop variant with a top bar and a
//! dock. The same state and the same clicks; only the panels and where popups go differ.

use super::render::Popup;
use super::Shell;
use crate::model::{Open, Shape};
use crate::view::dock::{dock_panel, dock_rise, TOP_HEIGHT};
use crate::view::{self, geometry, Look, View};
use ultar_surface::proto::Edge;
use ultar_ui::geom::Size;
use ultar_ui::tokens::{size, Space};
use ultar_ui::ui::UiError;

/// Edge and thickness of the shell's first panel.
pub fn bar_panel(shape: Shape) -> (Edge, f32) {
    if shape.is_top() {
        (Edge::Top, TOP_HEIGHT)
    } else {
        (Edge::Bottom, size::BAR_HEIGHT)
    }
}

/// Edge and thickness of the second panel, and whether its pixels have alpha: the dock,
/// `dock` points high (`dock.size`).
pub fn second_panel(shape: Shape, dock: u16) -> Option<(Edge, f32, bool)> {
    shape
        .is_top()
        .then_some((Edge::Bottom, dock_panel(dock), true))
}

/// The second panel's tree for a screen width.
pub fn build_second(s: &Shell, look: Look, width: f32) -> Result<Option<View>, UiError> {
    if s.shape.is_top() {
        view::dock::dock(&s.d, look, width, &s.tr).map(Some)
    } else {
        Ok(None)
    }
}

/// Size of the overview and its place relative to the first panel: the work area (what
/// the top bar and a dock of `dock` points leave).
pub(super) fn overview_area(shape: Shape, screen: Size, dock: u16) -> (Size, (i32, i32)) {
    if shape.is_top() {
        let h = (screen.h - TOP_HEIGHT - dock_panel(dock)).max(0.0);
        (Size::new(screen.w, h), (0, TOP_HEIGHT as i32))
    } else {
        geometry::work_area(screen)
    }
}

/// Where a menu of the bar opens (screen points from the left): at the control that was
/// clicked; opened by a key, the active app's menu at the start of the top bar, the quick
/// menu of Super+X at the start button (as on Windows), the others in the middle.
pub(super) fn menu_anchor(s: &Shell, look: Look, screen: Size) -> f32 {
    if let Some((_, x)) = s.anchor.filter(|(open, _)| *open == s.d.open) {
        return x;
    }
    let start = 30.0 * Space::S4.points();
    match (s.d.open, look.lang.direction().is_rtl()) {
        (Open::AppMenu, true) => screen.w - start,
        (Open::AppMenu, false) => start,
        (Open::SystemMenu, _) => start_button(s, look, screen.w).unwrap_or(screen.w / 2.0),
        _ => screen.w / 2.0,
    }
}

/// The middle of the start button (the top bar's overview button) in screen
/// points from the left, in either shape and direction. The panel is laid out once for it,
/// only while the quick menu opens by its key.
fn start_button(s: &Shell, look: Look, width: f32) -> Option<f32> {
    let mut bar = super::render::build_bar(s, look, width).ok()?;
    let _ = bar.ui.content_size();
    let node = bar
        .node(&view::Target::Start)
        .or_else(|| bar.node(&view::Target::Overview))?;
    bar.ui.rect(node).map(|r| r.x + r.w / 2.0)
}

/// Moves a popup laid out for the bottom bar to where it belongs with the top bar (whose
/// panel is the popups' parent, at the top-left corner of the screen): sheets and the
/// bar's menus hang below the top bar, a dock tile's menu stands above the dock (`dock`
/// points high), the rest keeps its place on the screen.
pub(super) fn for_top_bar(open: Open, popup: &mut Popup, screen: Size, dock: u16) {
    let bottom_panel = (screen.h - size::BAR_HEIGHT).round() as i32;
    let rise = dock_rise(dock).round() as i32;
    let gap = Space::S8.points();
    match open {
        Open::Overview | Open::None => {}
        Open::Quick(_)
        | Open::Calendar
        | Open::Clips
        | Open::Helper
        | Open::KeyboardMenu
        | Open::SignsMenu
        | Open::PowerMenu
        | Open::OutputMenu
        | Open::AppMenu
        | Open::SystemMenu => {
            popup.offset.1 = (TOP_HEIGHT + gap - popup.inset_top).round() as i32;
        }
        Open::TileMenu(_) | Open::DriveMenu(_) => {
            popup.offset.1 += bottom_panel - gap as i32 - rise;
        }
        Open::Apps(_)
        | Open::Start(_)
        | Open::Projection(_)
        | Open::MeshSend
        | Open::Leave(_)
        | Open::DeskMenu(..)
        | Open::WindowMenu(..)
        | Open::Beside(_)
        | Open::ItemMenu(..)
        | Open::Rename(_) => popup.offset.1 += bottom_panel,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panels_follow_the_shape() {
        assert_eq!(bar_panel(Shape::default()), (Edge::Bottom, 56.0));
        assert_eq!(bar_panel(Shape::TOP), (Edge::Top, 32.0));
        assert_eq!(second_panel(Shape::default(), 56), None);
        let dock = |size| second_panel(Shape::TOP, size);
        assert_eq!(dock(56), Some((Edge::Bottom, 68.0, true)));
        // dock.size: the panel reserves the dock's height and its distance from the edge
        assert_eq!(dock(96), Some((Edge::Bottom, 108.0, true)));
        assert_eq!(dock(32), Some((Edge::Bottom, 44.0, true)));
        let screen = Size::new(1440.0, 900.0);
        let (area, offset) = overview_area(Shape::TOP, screen, 56);
        assert_eq!((area.h, offset), (800.0, (0, 32)));
        assert_eq!(overview_area(Shape::TOP, screen, 96).0.h, 760.0);
        assert_eq!(overview_area(Shape::default(), screen, 96).1, (0, -844));
    }
}
