//! The clipboard bridge: the one client system service that may read the
//! clipboard without having the keyboard focus, and offer a selection whose
//! content it provides itself. That is the device mesh (`ultar-mesh`,
//! right `ui.clipboard-bridge`): it copies a selection to the paired devices
//! and offers entries copied there for local pasting.
//!
//! Rules (docs/archiv/integration/mesh-clipboard.md):
//! - The bridge is told of a user copy (`Event::SelectionChange`) but never
//!   while the session is locked, and a confidential selection (the content
//!   of a password field) is never offered to it – it fails closed.
//! - Text travels as `text/plain;charset=utf-8` up to [`CLIP_TEXT_MAX`];
//!   pictures as `image/png` up to [`CLIP_IMAGE_MAX`].
//! - A selection the bridge offers is marked as coming from another device.

use super::{ClientId, State};
use ultar_surface::proto::{ErrorCode, Event, Rights, CLIP_IMAGE_MIME, CLIP_TEXT_MIME};

/// The two types the bridge may read or offer.
fn bridge_mime(mime: &str) -> bool {
    mime == CLIP_TEXT_MIME || mime == CLIP_IMAGE_MIME
}

/// Kind code of a password field (`ultar-ime` `Purpose::password`).
pub const PASSWORD_PURPOSE: u8 = 2;
/// Longest clipboard text the bridge reads.
pub const CLIP_TEXT_MAX: usize = 16 * 1024;
/// Longest clipboard picture the bridge reads.
pub const CLIP_IMAGE_MAX: usize = 4 * 1024 * 1024;

impl State {
    /// The kind of the focused text field (`None`: focus is not in one).
    pub(super) fn focused_field_purpose(&self) -> Option<u8> {
        let key = self.focus?;
        self.surface(key).and_then(|s| s.field.kind)
    }

    /// The bridge offers a selection whose data it provides (copy came from
    /// another device), or the history an earlier one of this device. Refused without the
    /// right or while locked (the history: nothing happens, `clipboard_history.rs`).
    pub(super) fn bridge_set_selection(
        &mut self,
        client: ClientId,
        mimes: Vec<String>,
    ) -> Result<(), ErrorCode> {
        let history = self.is_history(client);
        if !self.is_bridge(client) && !history {
            return Err(ErrorCode::Permission);
        }
        if self.locked() {
            let refused = Err(ErrorCode::Permission);
            return if history { Ok(()) } else { refused };
        }
        // Only the two types that travel; anything else is malformed.
        if mimes.len() > 2 || mimes.iter().any(|m| !bridge_mime(m)) {
            return Err(ErrorCode::Malformed);
        }
        let was_remote = self.transfers.selection_remote();
        self.transfers
            .set_selection(client, mimes.clone(), false, !history);
        if let Some(focus) = self.focused_client() {
            let withdrawn = (mimes.is_empty() || history) && was_remote;
            let offered = mimes.clone();
            self.send(focus, Event::SelectionOffer { mimes: offered });
            if withdrawn {
                self.send(focus, Event::SelectionOrigin(None));
            }
        }
        if history {
            // chosen again: as if it had been copied again, for the paired devices too
            self.notify_bridge_selection(client, mimes, false);
        } else if !mimes.is_empty() {
            // (an offer taken back stays away: the history hears nothing it could offer again)
            self.notify_history(client, &mimes, false);
        }
        Ok(())
    }

    /// The bridge names the device of the entry it offers; the focused window learns it at
    /// once (its paste menu says "Paste from <device>"). Refused without the right or while
    /// locked; ignored when the current selection is not the bridge's (a newer copy won).
    pub(super) fn bridge_set_origin(
        &mut self,
        client: ClientId,
        origin: ultar_surface::proto::ClipOrigin,
    ) -> Result<(), ErrorCode> {
        if !self.is_bridge(client) || self.locked() {
            return Err(ErrorCode::Permission);
        }
        if self.transfers.set_origin(client, origin, self.now) {
            if let Some(focus) = self.focused_client() {
                let origin = self.transfers.selection_origin(self.now);
                self.send(focus, Event::SelectionOrigin(origin));
            }
        }
        Ok(())
    }

    /// The bridge reads the current selection's data (copy left the device
    /// for the paired devices). A confidential selection is never given out.
    pub(super) fn bridge_read_selection(
        &mut self,
        client: ClientId,
        mime: String,
    ) -> Result<(), ErrorCode> {
        let history = self.is_history(client);
        if !self.is_bridge(client) && !history {
            return Err(ErrorCode::Permission);
        }
        if self.locked() && !history {
            return Err(ErrorCode::Permission);
        }
        let withheld = self.transfers.selection_confidential() || self.locked();
        let offered = self.transfers.selection_mimes();
        // Never the bridge's own offer (that would loop), never a password,
        // only the two types that travel. The history reads another device's copy too, one at
        // a time.
        let owner = self.transfers.selection_owner().filter(|&o| {
            let free = match history {
                true => !self.transfers.reads(client),
                false => !self.transfers.selection_remote(),
            };
            o != client && free
        });
        let (true, Some(owner)) = (
            !withheld && bridge_mime(&mime) && offered.contains(&mime),
            owner,
        ) else {
            let transfer = self.transfers.empty();
            self.send(client, Event::TransferCancelled { transfer });
            return Ok(());
        };
        let limit = match (mime == CLIP_IMAGE_MIME, history) {
            (true, _) => CLIP_IMAGE_MAX,
            (false, true) => super::clipboard_history::HISTORY_TEXT_MAX,
            (false, false) => CLIP_TEXT_MAX,
        };
        self.begin_transfer(owner, client, &offered, mime, limit)
    }

    fn is_bridge(&self, client: ClientId) -> bool {
        self.clients
            .get(&client)
            .is_some_and(|c| c.rights.contains(Rights::CLIPBOARD_BRIDGE))
    }

    /// Tells every other bridge client of a copy that `from` made. Sent only from
    /// [`Request::SetSelection`], which already needs the focus, a recent user action and
    /// (indirectly) an unlocked session, and for an entry of the history offered again.
    pub(super) fn notify_bridge_selection(
        &mut self,
        from: ClientId,
        mimes: Vec<String>,
        confidential: bool,
    ) {
        // A lock screen may copy too: nothing of that reaches the bridge.
        if self.locked() {
            return;
        }
        let ids: Vec<ClientId> = self
            .clients
            .iter()
            .filter(|(&id, c)| id != from && c.rights.contains(Rights::CLIPBOARD_BRIDGE))
            .map(|(&id, _)| id)
            .collect();
        for id in ids {
            self.send(
                id,
                Event::SelectionChange {
                    mimes: mimes.clone(),
                    confidential,
                },
            );
        }
    }
}
