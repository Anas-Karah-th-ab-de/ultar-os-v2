//! The system's choice of a file (OFFEN-PLAN 9.2b): the Files window the launcher started for
//! an app gets the security frame and header ("Ultar asks") the compositor draws, and stands
//! in front of the windows of the app that asked. Until the person has chosen or cancelled,
//! that app's windows get neither the keyboard nor the pointer; every other app does.

use super::{ClientId, State, SurfaceKey, Window};
use ultar_surface::proto::{ErrorCode, SurfaceId};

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

    fn raise_window(&mut self, key: SurfaceKey) {
        if let Some(i) = self.window_index(key) {
            let w = self.windows.remove(i);
            let area = w.painted_area();
            self.windows.push(w);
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
        let mapped = self.windows[index].mapped;
        let w = &mut self.windows[index];
        w.picker = Some(Picker { ticket, asker });
        w.title.client_drawn = false;
        w.title.cache = None;
        let area = w.painted_area();
        self.damage_logical(area);
        // a client may name the ticket after its first picture: the window is shown already
        // and did not get the focus then
        if mapped && self.picker_may_focus(key) {
            self.focus_window(key);
        }
        Ok(())
    }

    fn uid_of(&self, client: ClientId) -> Option<u32> {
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
    /// app that asked, or with nothing.
    pub(super) fn picker_may_focus(&self, key: SurfaceKey) -> bool {
        let Some(asker) = self
            .window_index(key)
            .and_then(|i| self.windows[i].picker.as_ref())
            .map(|p| p.asker)
        else {
            return false;
        };
        self.focus
            .is_none_or(|f| self.uid_of(f.client) == Some(asker))
    }
}
