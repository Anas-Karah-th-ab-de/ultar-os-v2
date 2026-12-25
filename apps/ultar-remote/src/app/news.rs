//! What the mesh tells the window: the devices, and how the session goes on.

use super::{Phase, RemoteApp};
use crate::picture::Remote;
use ultar_bus::messages::mesh::Peer;
use ultar_bus::messages::mesh_view::{EndReason, ViewEvent};
use ultar_ui::ui::UiError;

impl RemoteApp {
    pub(super) fn peers_changed(&mut self, peers: Vec<Peer>) -> Result<(), UiError> {
        let shown = |app: &RemoteApp| -> Vec<(String, String)> {
            let all = app.candidates();
            all.iter().map(|p| (p.id.clone(), p.name.clone())).collect()
        };
        let before = shown(self);
        self.peers = peers;
        let now = shown(self);
        // the chosen device stays chosen, wherever it stands in the list now
        let chosen = before.get(self.choice).map(|(id, _)| id);
        let at = now.iter().position(|(id, _)| Some(id) == chosen);
        self.choice = at.unwrap_or(0);
        if before != now && self.phase == Phase::Choose {
            return self.rebuild();
        }
        Ok(())
    }

    pub(super) fn view_event(&mut self, event: ViewEvent) -> Result<(), UiError> {
        match (self.phase, event) {
            (Phase::Waiting, ViewEvent::Waiting { name }) => {
                if let Some(t) = self.target.as_mut() {
                    t.1 = name;
                }
                self.rebuild()
            }
            (Phase::Waiting | Phase::Running, ViewEvent::Running { width, height }) => {
                self.sized(width, height)
            }
            (Phase::Running, ViewEvent::Picture { x, y, w, h, data }) => {
                if let Some(r) = self.remote.as_mut() {
                    self.dirty |= r.write(x, y, w, h, &data);
                }
                Ok(())
            }
            (Phase::Waiting | Phase::Running, ViewEvent::Ended { reason }) => {
                let phase = match reason {
                    EndReason::Refused => Phase::Refused,
                    other => Phase::Ended(other),
                };
                self.leave(phase)
            }
            _ => Ok(()),
        }
    }

    /// The other screen is on, or what it shows has a new size (the person there drew the
    /// window larger): an empty picture of that size, its pieces follow.
    fn sized(&mut self, width: u32, height: u32) -> Result<(), UiError> {
        let Some(remote) = Remote::new(width, height) else {
            self.port.stop();
            return self.leave(Phase::Ended(EndReason::Lost));
        };
        self.remote = Some(remote);
        // a position on the old picture means nothing on the new one
        self.mouse.pending = None;
        self.waiting_since = None;
        if self.phase == Phase::Running {
            self.dirty = true;
            return Ok(());
        }
        self.phase = Phase::Running;
        self.rebuild()
    }
}
