//! The system's choice of a file (OFFEN-PLAN 9.2b): the Files window the launcher started for
//! an app gets the security frame and header ("Ultar asks") the compositor draws, and stands
//! in front of the windows of the app that asked. Until the person has chosen or cancelled,
//! that app's windows get neither the keyboard nor the pointer; every other app does.
//!
//! An app that shows no window asks for nothing: the compositor alone knows what is on the
//! screen, so it is here that such a picker is closed again (OFFEN-PLAN 9.2d) – Files answers
//! "cancelled". On the phone, where windows have no title bar, a picker keeps the
//! compositor's: it covers the work area drawn in by the ring's width, as a system dialog
//! does (9.2b).

use super::{ClientId, State, SurfaceKey, Window};
use crate::geom::Rect;
use ultar_surface::proto::{ErrorCode, OutputId, SurfaceId, WindowState};

/// What makes a window a picker: the launcher's ticket and who asked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picker {
    /// The ticket the window named (good for one window).
    pub ticket: String,
    /// The uid of the app that asked (0: a system service, no window is held back).
    pub asker: u32,
}

impl Window {
    /// Wears the security frame and header: a system dialog or the system's choice of a file.
    pub fn framed(&self) -> bool {
        self.secure || self.picker.is_some()
    }
}

impl State {
    /// Raises a window and gives it the keyboard focus; the picker an app waits for comes to
    /// the front with the app's window and keeps the focus.
    pub fn focus_window(&mut self, key: SurfaceKey) {
        self.raise_window(key);
        if let Some(picker) = self.picker_over(key.client) {
            self.raise_window(picker);
        }
        self.set_focus(Some(key));
    }

    pub(super) fn raise_window(&mut self, key: SurfaceKey) {
        if let Some(i) = self.window_index(key) {
            let w = self.windows.remove(i);
            let area = w.painted_area();
            let at = self.stack_end(w.place.on_top);
            self.windows.insert(at, w);
            self.damage_logical(area);
        }
    }

    /// `PickerFrame`: the toplevel is the picker the launcher started with `ticket`. Nothing
    /// happens unless the launcher's file names this very client's uid for the ticket: the
    /// window stays an ordinary one, without the frame.
    pub(super) fn picker_frame(
        &mut self,
        client: ClientId,
        surface: SurfaceId,
        ticket: String,
    ) -> Result<(), ErrorCode> {
        let uid = self.uid_of(client).ok_or(ErrorCode::UnknownObject)?;
        let key = self.own_surface(client, surface)?;
        let index = self.window_index(key).ok_or(ErrorCode::UnknownObject)?;
        let taken = self
            .windows
            .iter()
            .any(|w| w.picker.as_ref().is_some_and(|p| p.ticket == ticket));
        let asker = self.config.rights.asker_of(&ticket, uid);
        let (Some(asker), false, false) = (asker, taken, self.windows[index].secure) else {
            return Ok(());
        };
        if asker != 0 && !self.shows_a_window(asker) {
            self.request_close(key);
            return Ok(());
        }
        let mapped = self.windows[index].mapped;
        let w = &mut self.windows[index];
        w.picker = Some(Picker { ticket, asker });
        w.title.client_drawn = false;
        w.title.cache = None;
        let area = w.painted_area();
        self.damage_logical(area);
        if self.session.shell.phone.on {
            self.phone_window(index);
        }
        // a client may name the ticket after its first picture: the window is shown already
        // and did not get the focus then
        if mapped && self.picker_may_focus(key) {
            self.focus_window(key);
        }
        Ok(())
    }

    /// Whether the app with `uid` shows a window: open and not minimised (also one on another
    /// workspace: the person put it there); on the phone the one in front, the only one seen.
    fn shows_a_window(&self, uid: u32) -> bool {
        let shown = |w: &&Window| w.mapped && w.state != WindowState::Minimized && !w.framed();
        let its = |w: &Window| self.uid_of(w.key.client) == Some(uid);
        let mut windows = self.windows.iter().rev().filter(shown);
        if self.session.shell.phone.on {
            return windows.next().is_some_and(its);
        }
        windows.any(its)
    }

    /// Where a maximised window lies on `output`: the work area; on the phone a picker is
    /// drawn in by the ring's width, so that its security frame is seen on all four sides.
    pub(super) fn maximized_area(&self, index: usize, output: OutputId) -> Rect {
        let work = self.work_area(output);
        let phone = self.session.shell.phone.on;
        if !phone || self.windows.get(index).is_none_or(|w| w.picker.is_none()) {
            return work;
        }
        let t = crate::decor_marks::FRAME.ceil() as i32;
        Rect::new(work.x + t, work.y + t, work.w - 2 * t, work.h - 2 * t)
    }

    /// A picker on the phone stays where it is: nothing moves or shrinks it.
    pub(super) fn fixed_picker(&self, index: usize) -> bool {
        self.session.shell.phone.on && self.windows.get(index).is_some_and(|w| w.picker.is_some())
    }

    pub(super) fn uid_of(&self, client: ClientId) -> Option<u32> {
        self.clients.get(&client).map(|c| c.conn.peer.uid)
    }

    /// The picker that holds back the surfaces of `client`: the topmost one shown for its uid.
    pub(super) fn picker_over(&self, client: ClientId) -> Option<SurfaceKey> {
        let uid = self.uid_of(client).filter(|&uid| uid != 0)?;
        let holds = |w: &&Window| {
            w.visible()
                && w.key.client != client
                && w.picker.as_ref().is_some_and(|p| p.asker == uid)
        };
        self.windows.iter().rev().find(holds).map(|w| w.key)
    }

    /// Whether the picker `key` may take the focus as it appears: the person works with the
    /// app that asked, or with nothing – or a part of the system asked (uid 0), which does so
    /// only for a person's request (the helper sends a file they name to nobody else).
    pub(super) fn picker_may_focus(&self, key: SurfaceKey) -> bool {
        let Some(asker) = self
            .window_index(key)
            .and_then(|i| self.windows[i].picker.as_ref())
            .map(|p| p.asker)
        else {
            return false;
        };
        let works_with = |f: SurfaceKey| self.uid_of(f.client) == Some(asker);
        asker == 0 || self.focus.is_none_or(works_with)
    }
}
