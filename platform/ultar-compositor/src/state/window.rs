//! A toplevel window: what the compositor keeps of it and what it covers on the screen.

use super::SurfaceKey;
use crate::decor::{Button, TitleKey, TITLEBAR};
use crate::geom::Rect;
use crate::pixels::Image;
use crate::wm::Snap;
use ultar_surface::proto::WindowState;

/// A toplevel window.
#[derive(Debug)]
pub struct Window {
    /// Its surface.
    pub key: SurfaceKey,
    /// Frame (title bar + content) in logical points.
    pub frame: Rect,
    /// State.
    pub state: WindowState,
    /// Snap position (normal state only).
    pub snap: Option<Snap>,
    /// What it returns to.
    pub back: WayBack,
    /// Geometry waiting for the client to draw it: (serial, frame).
    pub pending: Option<(u32, Rect)>,
    /// Shown (has content).
    pub mapped: bool,
    /// The app does not answer pings.
    pub unresponsive: bool,
    /// The title bar: its buttons, its rendered picture, or the app's own.
    pub title: TitleBar,
    /// A system dialog (trusted path): stacked above the panels, modal,
    /// marked with the lock icon in a title bar apps cannot cover.
    pub secure: bool,
    /// The system's choice of a file for an app (`state/picker.rs`): the security frame, in
    /// front of the windows of the app that asked.
    pub picker: Option<super::Picker>,
    /// Focus when mapped, if the grant is still valid then (an activation
    /// token was presented before the window had content).
    pub activate_on_map: Option<super::Grant>,
    /// Id in the shell's window list (never reused in the session).
    pub id: u32,
    /// Its workspace and whether that one is shown.
    pub place: Place,
    /// The layout it last typed with (`keyboard.per_window`); back on focus.
    pub layout: Option<usize>,
}

/// What a window returns to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WayBack {
    /// State before minimising.
    pub state: WindowState,
    /// Frame to return to from maximised/snapped/fullscreen.
    pub frame: Rect,
}

/// A window's title bar.
#[derive(Debug, Default)]
pub struct TitleBar {
    /// Buttons under the pointer and held.
    pub buttons: TitleButtons,
    /// Rendered title bar and what it was rendered for.
    pub cache: Option<(TitleKey, Image)>,
    /// The app draws its own header (`ClientHeader`, right `ui.client-header`).
    pub client_drawn: bool,
    /// The helper operates the window now: the bar shows the badge "Helper" (only the
    /// shell sets it, `Request::MarkWindow`).
    pub helper: bool,
    /// The origin tag of a window without the compositor's bar (`crate::origin_tag`).
    pub tag: Option<(crate::origin_tag::TagKey, crate::pixels::Image)>,
    /// Fullscreen: the tag shows until this time (ms), set when the window gets the focus.
    pub tag_until: u64,
}

/// The title bar buttons a window shows as hovered or held.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TitleButtons {
    /// Under the pointer.
    pub hover: Option<Button>,
    /// Held.
    pub pressed: Option<Button>,
}

/// Where a window lives among the workspaces.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Place {
    /// Its workspace, or `ALL_WORKSPACES`.
    pub workspace: u8,
    /// Its workspace is the one shown (always for `ALL_WORKSPACES`).
    pub shown: bool,
    /// Phone mode: no title bar.
    pub bare: bool,
    /// Before its first frame: the frame it opens with instead of the usual one – the place
    /// the person kept for its app (`places.rs`).
    pub wish: Option<Rect>,
    /// It came without the person's sign and opened behind the window in use; nobody has turned
    /// to it yet (`windows.rs`, `put_behind`): the bar marks its app.
    pub waiting: bool,
    /// The person keeps it above the others (`window_menu.rs`).
    pub on_top: bool,
    /// Until then (ms) its app is taken to be closing it: it was asked to (`windows.rs`,
    /// `request_close`). 0: it was not. After that the person went on with it, as when they
    /// answered "Save the changes?" with "Cancel".
    pub closing_until: u64,
}

impl Window {
    pub(super) fn new(key: SurfaceKey, id: u32, workspace: u8) -> Window {
        Window {
            id,
            key,
            frame: Rect::default(),
            state: WindowState::Normal,
            snap: None,
            back: WayBack {
                state: WindowState::Normal,
                frame: Rect::default(),
            },
            pending: None,
            mapped: false,
            unresponsive: false,
            title: TitleBar::default(),
            secure: false,
            picker: None,
            activate_on_map: None,
            place: Place {
                workspace,
                shown: true,
                bare: false,
                wish: None,
                waiting: false,
                on_top: false,
                closing_until: 0,
            },
            layout: None,
        }
    }

    /// Has compositor decorations (not fullscreen, not in phone mode, not drawing its own
    /// header).
    pub fn decorated(&self) -> bool {
        self.state != WindowState::Fullscreen && !self.place.bare && !self.title.client_drawn
    }

    /// Visible on screen.
    pub fn visible(&self) -> bool {
        self.mapped && self.state != WindowState::Minimized && self.place.shown
    }

    /// Where it stands and how; a minimised one, where it comes back to.
    pub(super) fn stands(&self) -> (Rect, WindowState) {
        let frame = self.pending.map_or(self.frame, |(_, frame)| frame);
        match self.state {
            WindowState::Minimized => (frame, self.back.state),
            state => (frame, state),
        }
    }

    /// The content rectangle (logical).
    pub fn content(&self) -> Rect {
        content_of(self.frame, self.decorated())
    }

    /// Rounded corners and shadow (normal, not snapped).
    pub fn floating(&self) -> bool {
        self.state == WindowState::Normal && self.snap.is_none()
    }

    /// Everything the window paints, shadow included (logical).
    pub fn painted_area(&self) -> Rect {
        // the origin tag of a window with its own header hangs over its top edge
        let above = if self.title.client_drawn {
            crate::origin_tag::ABOVE
        } else {
            0
        };
        if !self.floating() {
            let f = self.frame;
            if self.framed() {
                let t = crate::decor_marks::FRAME.ceil() as i32;
                return Rect::new(f.x - t, f.y - t, f.w + 2 * t, f.h + 2 * t);
            }
            return Rect::new(f.x, f.y - above, f.w, f.h + above);
        }
        let blur = ultar_ui::tokens::shadow::BLUR.ceil() as i32;
        let off = ultar_ui::tokens::shadow::OFFSET_Y.ceil() as i32;
        let top = blur.max(above);
        Rect::new(
            self.frame.x - blur,
            self.frame.y - top,
            self.frame.w + 2 * blur,
            self.frame.h + top + blur + off,
        )
    }
}

/// Content of a frame.
pub fn content_of(frame: Rect, decorated: bool) -> Rect {
    if decorated {
        Rect::new(
            frame.x,
            frame.y + TITLEBAR,
            frame.w,
            (frame.h - TITLEBAR).max(1),
        )
    } else {
        frame
    }
}
