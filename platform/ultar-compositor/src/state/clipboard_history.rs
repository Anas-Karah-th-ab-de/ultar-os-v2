//! The clipboard's history (OFFEN-PLAN 11.14): the desktop shell keeps what was copied last and
//! shows it with Super+V. Its right `ui.clipboard-history` goes further than the mesh's bridge
//! (`clipboard_bridge.rs`): it also reads what came from another device, an earlier entry it
//! offers again counts as a copy of this device, and it has the chosen one pasted.
//!
//! What stays as it is: a confidential copy (from a password field, or marked by a password
//! manager) is never given out, and while the session is locked nothing is read or pasted. The
//! desktop hangs on the shell's connection, so a question that comes too late – the screen was
//! locked, the copy is gone – is answered with nothing instead of an error.

use super::{ClientId, State};
use crate::keymap::Output as KeyOutput;
use ultar_surface::proto::{ErrorCode, Event, Modifiers, Rights};

/// Longest text the history reads.
pub const HISTORY_TEXT_MAX: usize = 256 * 1024;

/// Linux key codes of Ctrl+V.
const LEFTCTRL: u16 = 29;
const V: u16 = 47;

impl State {
    /// The keeper of the history.
    pub(super) fn is_history(&self, client: ClientId) -> bool {
        self.clients
            .get(&client)
            .is_some_and(|c| c.rights.contains(Rights::CLIPBOARD_HISTORY))
    }

    /// Tells the keepers of the history of a copy that `from` made; no types: `from` is gone and
    /// what it had copied with it.
    pub(super) fn notify_history(&mut self, from: ClientId, mimes: &[String], confidential: bool) {
        if self.locked() {
            return;
        }
        let ids: Vec<ClientId> = (self.clients.keys().copied())
            .filter(|&id| id != from && self.is_history(id))
            .collect();
        for id in ids {
            let mimes = mimes.to_vec();
            self.send(
                id,
                Event::SelectionChange {
                    mimes,
                    confidential,
                },
            );
        }
    }

    /// `ClipboardPaste`: the window that has the keys gets Ctrl+V, as from the keyboard – every
    /// app pastes with it, also one from another system. Only for the press or key that chose
    /// the entry, and only while that entry is what the clipboard holds.
    pub(super) fn clipboard_paste(
        &mut self,
        client: ClientId,
        serial: u32,
    ) -> Result<(), ErrorCode> {
        self.require(client, Rights::CLIPBOARD_HISTORY)?;
        let own = self.transfers.selection_owner() == Some(client);
        if self.locked() || !own || !self.user_action(client, serial) {
            return Ok(());
        }
        let Some(focus) = self.text_target().filter(|k| k.client != client) else {
            return Ok(());
        };
        let ctrl = Modifiers(Modifiers::CTRL);
        for (code, state, held, output) in [
            (LEFTCTRL, 1, ctrl, KeyOutput::None),
            (V, 1, ctrl, KeyOutput::Char('v')),
            (V, 0, ctrl, KeyOutput::None),
            (LEFTCTRL, 0, Modifiers::default(), KeyOutput::None),
        ] {
            let serial = if state == 1 {
                self.user_serial(focus.client)
            } else {
                self.next_serial()
            };
            self.deliver_key(focus, code, state, held, (output, serial));
        }
        Ok(())
    }
}
