//! The window menu (board *WindowMenu*, DESKTOP-SPEC §5.2, OFFEN-PLAN 11.14): Alt+Space or a right
//! click on a title bar. The compositor says which window and where; it also moves and resizes
//! a window by the arrow keys and keeps one on top. The menu stands on the window's display.

use super::{Effect, Outcome, Shell};
use crate::model::Open;
use crate::view::overview::MAX_WORKSPACES;
use ultar_surface::proto::{OutputInfo, ShellWindow, WindowAction, WindowState, ALL_WORKSPACES};
use ultar_ui::geom::{Point, Rect};
use ultar_ui::widgets::{Label, Menu, MenuItem};

const MOVE: u32 = 800;
const RESIZE: u32 = 801;
const MINIMIZE: u32 = 802;
const MAXIMIZE: u32 = 803;
const ON_TOP: u32 = 804;
const EVERYWHERE: u32 = 805;
const TO_WORKSPACE: u32 = 806;
const TO_DISPLAY: u32 = 807;
const CLOSE: u32 = 808;
/// Workspaces start here (one past the last: a new one).
const WORKSPACE_BASE: u32 = 820;
/// Displays start here (index into the outputs).
const DISPLAY_BASE: u32 = 860;

/// The compositor asks for the menu of `window` at a point of the desktop.
pub(super) fn wanted(s: &mut Shell, window: u32, (x, y): (i32, i32)) -> Outcome {
    if !s.d.windows.iter().any(|w| w.id == window) {
        return Outcome::none();
    }
    s.d.open = Open::WindowMenu(window, x, y);
    Outcome::surfaces()
}

fn item(id: u32, key: &str) -> MenuItem {
    MenuItem::new(id, Label::key(key))
}

/// The item, not to be chosen unless `on`.
fn only(item: MenuItem, on: bool) -> MenuItem {
    if on {
        item
    } else {
        item.disabled()
    }
}

/// The menu of a window (empty when it went).
pub(super) fn menu(s: &Shell, window: u32) -> Menu {
    let Some(w) = s.d.windows.iter().find(|w| w.id == window) else {
        return Menu::new(vec![only(item(CLOSE, "desk.win.close"), false)]);
    };
    // a window that fills its screen has nowhere to go
    let free = w.state == WindowState::Normal;
    let maximized = w.state == WindowState::Maximized;
    let size = if maximized {
        "desk.win.restore"
    } else {
        "desk.win.maximize"
    };
    let mut items = vec![
        only(item(MOVE, "desk.win.move"), free),
        only(item(RESIZE, "desk.win.resize"), free),
        item(MINIMIZE, "desk.win.minimize").separated(),
        item(MAXIMIZE, size).shortcut(Label::key("desk.win.maximize.keys")),
        item(ON_TOP, "desk.win.on_top")
            .checked(w.on_top)
            .separated(),
    ];
    if s.d.overview.workspaces.is_some() {
        let everywhere = w.workspace == ALL_WORKSPACES;
        items.push(item(EVERYWHERE, "desk.win.everywhere").checked(everywhere));
        items.push(item(TO_WORKSPACE, "desk.win.to_workspace").submenu(workspaces(s, w)));
    }
    if s.d.outputs.len() > 1 {
        items.push(item(TO_DISPLAY, "desk.win.to_display").submenu(displays(s, w)));
    }
    let close = item(CLOSE, "desk.win.close").shortcut(Label::key("desk.win.close.keys"));
    items.push(close.separated());
    Menu::new(items)
}

/// Every workspace, the window's own not to be chosen, and a new one while one can be added.
fn workspaces(s: &Shell, w: &ShellWindow) -> Menu {
    let (current, count) = s.d.overview.workspaces.unwrap_or((0, 1));
    let line = |i: u8| {
        let n = (u32::from(i) + 1).to_string();
        let key = if i == current {
            "desk.win.workspace_current"
        } else {
            "desk.ov.workspace"
        };
        let label = Label::key_with(key, &[("n", &n)]);
        let item = MenuItem::new(WORKSPACE_BASE + u32::from(i), label);
        only(item, w.workspace != i)
    };
    let mut items: Vec<MenuItem> = (0..count).map(line).collect();
    if !s.d.prefs.workspaces_fixed && count < MAX_WORKSPACES {
        let new = item(WORKSPACE_BASE + u32::from(count), "desk.ov.new_workspace");
        items.push(new.separated());
    }
    Menu::new(items)
}

/// Every display by its number, as Settings › Displays counts them; its own not to be chosen.
fn displays(s: &Shell, w: &ShellWindow) -> Menu {
    let line = |(i, o): (usize, &OutputInfo)| {
        let n = (i + 1).to_string();
        let key = if o.primary {
            "desk.win.display_main"
        } else {
            "desk.win.display"
        };
        let label = Label::key_with(key, &[("n", &n)]);
        only(
            MenuItem::new(DISPLAY_BASE + i as u32, label),
            o.id != w.output,
        )
    };
    Menu::new(s.d.outputs.iter().enumerate().map(line).collect())
}

/// A chosen item.
pub(super) fn chosen(s: &mut Shell, window: u32, id: u32) -> Outcome {
    let act = |action| Outcome::effect(Effect::Window(window, action));
    let Some(w) = s.d.windows.iter().find(|w| w.id == window) else {
        return Outcome::none();
    };
    match id {
        MOVE => act(WindowAction::Move),
        RESIZE => act(WindowAction::Resize),
        MINIMIZE => act(WindowAction::Minimize),
        MAXIMIZE => act(WindowAction::ToggleMaximize),
        ON_TOP => act(WindowAction::ToggleOnTop),
        CLOSE => act(WindowAction::Close),
        EVERYWHERE => {
            let current = s.d.overview.workspaces.map_or(0, |(current, _)| current);
            let there = if w.workspace == ALL_WORKSPACES {
                current
            } else {
                ALL_WORKSPACES
            };
            Outcome::effect(Effect::ToWorkspace(window, there))
        }
        id if id >= DISPLAY_BASE => match s.d.outputs.get((id - DISPLAY_BASE) as usize) {
            Some(o) => Outcome::effect(Effect::ToDisplay(window, o.id)),
            None => Outcome::none(),
        },
        id if id >= WORKSPACE_BASE => match u8::try_from(id - WORKSPACE_BASE) {
            Ok(index) => Outcome::effect(Effect::ToWorkspace(window, index)),
            Err(_) => Outcome::none(),
        },
        _ => Outcome::none(),
    }
}

/// The place of a display on the desktop, in logical points.
fn place(o: &OutputInfo) -> Rect {
    let scale = o.scale_milli.max(1) as f32 / 1000.0;
    let (w, h) = (o.width as f32 / scale, o.height as f32 / scale);
    Rect::new(o.x as f32, o.y as f32, w, h)
}

/// The display a point of the desktop lies on, and the main one: their places.
pub(super) fn display_at(outputs: &[OutputInfo], at: Point) -> Option<(Rect, Rect)> {
    let main = outputs.iter().find(|o| o.primary).or(outputs.first())?;
    let holds = |r: &Rect| (r.x..r.x + r.w).contains(&at.x) && (r.y..r.y + r.h).contains(&at.y);
    let here = outputs.iter().map(place).find(holds);
    Some((here.unwrap_or(place(main)), place(main)))
}
