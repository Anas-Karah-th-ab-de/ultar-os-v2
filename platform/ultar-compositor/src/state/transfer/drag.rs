//! Drag and drop between windows (`proto::drag`): who hears what while the pointer carries data.
//!
//! A drag starts only from a press the source still holds. The surface under the pointer hears
//! the offered types, the place and whether they come from its own app, and answers whether it
//! would take a drop; the source hears that answer, not whose it is. The data goes to the one client the person lets go over. A drag
//! ends with the button, with Escape, with the lock and with its source.

use super::Dropped;
use crate::decor::Part;
use crate::state::input::PointerGrab;
use crate::state::{ClientId, State, SurfaceKey};
use ultar_hal::KeyState;
use ultar_surface::proto::{CursorShape, DragEvent, ErrorCode, Event, SurfaceId};

/// Linux code of the key that gives a drag up.
const KEY_ESC: u16 = 1;

/// The drag in progress.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Drag {
    source: ClientId,
    mimes: Vec<String>,
    /// The surface under the pointer that heard of it.
    over: Option<SurfaceKey>,
    /// What that surface answered (`None`: nothing yet, or it does not know of drags).
    takes: Option<bool>,
}

impl State {
    /// `StartDrag`: from the press the client still holds. Without one (it ended before the
    /// request came, or it was another window's) nothing starts and the client hears so.
    pub(super) fn start_drag(
        &mut self,
        client: ClientId,
        serial: u32,
        mimes: Vec<String>,
    ) -> Result<(), ErrorCode> {
        if mimes.is_empty() {
            return Err(ErrorCode::Permission);
        }
        let held =
            matches!(self.pointer.grab, Some(PointerGrab::Implicit(k)) if k.client == client);
        if !held || !self.user_action(client, serial) {
            self.send(client, Event::Drag(DragEvent::Ended { dropped: false }));
            return Ok(());
        }
        self.transfers.drag = Some(Drag {
            source: client,
            mimes,
            over: None,
            takes: None,
        });
        self.pointer.grab = Some(PointerGrab::Drag(client));
        self.drag_motion();
        Ok(())
    }

    /// The pointer moved with a drag: the surface under it hears where, the one it left that it
    /// is gone.
    pub(in crate::state) fn drag_motion(&mut self) {
        let hit = match self.hit_test(self.pointer.x, self.pointer.y) {
            Some((key, Part::Content, _)) => Some(key),
            _ => None,
        };
        let Some(old) = self.transfers.drag.as_ref().map(|d| d.over) else {
            return;
        };
        if old != hit {
            self.drag_gone();
        }
        let Some((key, (x, y))) = hit.and_then(|k| Some((k, self.surface_point(k)?))) else {
            return;
        };
        let surface = key.surface;
        let source = self.transfers.drag.as_ref().map(|d| d.source);
        let own_app = source.is_some_and(|s| self.same_app(s, key.client));
        let heard = match self.transfers.drag.as_mut() {
            Some(drag) if drag.over != hit => {
                drag.over = hit;
                let mimes = drag.mimes.clone();
                DragEvent::Enter {
                    surface,
                    x,
                    y,
                    mimes,
                    own_app,
                }
            }
            _ => DragEvent::Motion { surface, x, y },
        };
        self.send(key.client, Event::Drag(heard));
    }

    /// Whether two connections are one app's: every app runs under a user id of its own.
    fn same_app(&self, a: ClientId, b: ClientId) -> bool {
        let uid = |c: &ClientId| self.clients.get(c).map(|c| c.conn.peer.uid);
        a == b || (uid(&a).is_some() && uid(&a) == uid(&b))
    }

    /// The surface that heard of the drag last has it no longer.
    fn drag_gone(&mut self) {
        let over = self.transfers.drag.as_mut().and_then(|d| d.over.take());
        if let Some(SurfaceKey { client, surface }) = over {
            self.send(client, Event::Drag(DragEvent::Leave { surface }));
        }
        self.drag_answered(None);
    }

    /// `AcceptDrag`: counts only from the surface the drag is over now.
    pub(super) fn accept_drag(&mut self, client: ClientId, surface: SurfaceId, accept: bool) {
        let from = SurfaceKey { client, surface };
        if self.transfers.drag.as_ref().and_then(|d| d.over) == Some(from) {
            self.drag_answered(Some(accept));
        }
    }

    /// Remembers what the surface under the pointer says; the source hears a change.
    fn drag_answered(&mut self, takes: Option<bool>) {
        let Some(drag) = self.transfers.drag.as_mut() else {
            return;
        };
        let taken = takes == Some(true);
        let changed = taken != (drag.takes == Some(true));
        drag.takes = takes;
        let source = drag.source;
        if changed {
            self.send(source, Event::Drag(DragEvent::Taken { taken }));
        }
    }

    /// The pointer was released during a drag: the surface under it is offered the data, unless
    /// it said that it does not take it.
    pub(in crate::state) fn drop_on_pointer(&mut self) {
        // a window may have come up or gone since the last motion
        self.drag_motion();
        let taken = self.transfers.drag.as_ref().map(|d| d.takes);
        if taken == Some(Some(false)) {
            self.drag_gone();
        }
        let Some(drag) = self.transfers.drag.take() else {
            return;
        };
        let at = drag.over.and_then(|k| Some((k, self.surface_point(k)?)));
        let ended = DragEvent::Ended {
            dropped: at.is_some(),
        };
        self.send(drag.source, Event::Drag(ended));
        let Some((SurfaceKey { client, surface }, (x, y))) = at else {
            return;
        };
        self.transfers.dropped = Some(Dropped {
            source: drag.source,
            target: client,
            mimes: drag.mimes.clone(),
            deadline: self.now + self.config.limits.transfer.ms,
        });
        self.send(
            client,
            Event::DropOffer {
                surface,
                x,
                y,
                mimes: drag.mimes,
            },
        );
    }

    /// `ReadDrop`: the client the person dropped it on reads it, once. The source hears which
    /// transfer asks for the dragged data (its clipboard may be read at the same time). A second
    /// read, or one that comes too late, gets nothing; a client nothing was dropped on is refused.
    pub(super) fn read_drop(&mut self, client: ClientId, mime: String) -> Result<(), ErrorCode> {
        let dropped = self.transfers.dropped.as_mut();
        let Some(d) = dropped.filter(|d| d.target == client) else {
            return Err(ErrorCode::Permission);
        };
        let (source, mimes) = (d.source, d.spend());
        if mimes.is_empty() {
            let transfer = self.transfers.empty();
            self.send(client, Event::TransferCancelled { transfer });
            return Ok(());
        }
        if self.can_transfer(client, &mimes, &mime).is_ok() {
            let transfer = self.transfers.upcoming();
            self.send(source, Event::Drag(DragEvent::Read { transfer }));
        }
        let limit = self.config.limits.transfer.bytes;
        self.begin_transfer(source, client, &mimes, mime, limit)
    }

    /// Ends a drag without a drop (Escape, the lock, its source is gone).
    pub(in crate::state) fn cancel_drag(&mut self) {
        self.drag_gone();
        let Some(drag) = self.transfers.drag.take() else {
            return;
        };
        if matches!(self.pointer.grab, Some(PointerGrab::Drag(_))) {
            self.pointer.grab = None;
        }
        let ended = DragEvent::Ended { dropped: false };
        self.send(drag.source, Event::Drag(ended));
    }

    /// The drag ends when its source goes; a target that goes hears nothing any more.
    pub(in crate::state) fn drag_client_gone(&mut self, client: ClientId) {
        let source = self.transfers.drag.as_ref().map(|d| d.source);
        if source == Some(client) {
            self.cancel_drag();
        }
    }

    /// A surface goes: it is not the drag's target any more.
    pub(in crate::state) fn drag_surface_gone(&mut self, key: SurfaceKey) {
        if self.transfers.drag.as_ref().and_then(|d| d.over) == Some(key) {
            if let Some(drag) = self.transfers.drag.as_mut() {
                drag.over = None;
            }
            self.drag_answered(None);
        }
    }

    /// Escape gives a drag up. `true`: the key was used for that.
    pub(in crate::state) fn drag_key(&mut self, code: u16, state: KeyState) -> bool {
        let used = code == KEY_ESC && state == KeyState::Pressed && self.transfers.drag.is_some();
        if used {
            self.cancel_drag();
            self.update_hover();
        }
        used
    }

    /// The pointer while data is dragged: the window under it takes it, does not, or did not say.
    pub(in crate::state) fn drag_cursor(&self) -> Option<CursorShape> {
        let drag = self.transfers.drag.as_ref()?;
        Some(match (drag.over, drag.takes) {
            (Some(_), Some(true)) => CursorShape::Move,
            (Some(_), None) => CursorShape::Default,
            _ => CursorShape::NotAllowed,
        })
    }
}
