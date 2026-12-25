//! The free half beside a docked window (`windows.snap_suggest`, OFFEN-PLAN 11.12) and the
//! windows that could fill it.

use super::Desktop;
use ultar_surface::proto::{ShellWindow, ALL_WORKSPACES};

/// The free half of a display, as the compositor names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Half {
    /// The window docked to the other half.
    pub beside: u32,
    /// Its corner on the desktop, in logical points.
    pub corner: (i32, i32),
    /// Its size.
    pub size: (u32, u32),
}

impl Half {
    /// The half beside the window `beside`, as the compositor sends it.
    pub fn of(beside: u32, (x, y, w, h): ultar_surface::proto::beside::Half) -> Half {
        Half {
            beside,
            corner: (x, y),
            size: (w, h),
        }
    }
}

/// The other windows of the shown workspace, minimised ones too, the uppermost first.
pub fn candidates(d: &Desktop, beside: u32) -> Vec<&ShellWindow> {
    let shown = d.overview.workspaces.map_or(0, |(current, _)| current);
    let here = |w: &&ShellWindow| w.workspace == shown || w.workspace == ALL_WORKSPACES;
    let others = d.windows.iter().rev().filter(|w| w.id != beside);
    others.filter(here).collect()
}
