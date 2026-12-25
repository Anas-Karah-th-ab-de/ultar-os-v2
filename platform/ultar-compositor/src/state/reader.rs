//! The screen reader at the compositor (right `ui.screen-reader`; OFFEN-PLAN 1.5, 1.9): it
//! reads the surface that has the keys, whatever it is – a window, a sheet of the shell, a
//! system dialog, the lock screen – and again after every change. The next tree is asked for
//! only when the last one was told, at most every [`READER_MS`] and only while the reader keeps
//! up: an idle screen costs nothing.
//!
//! It may operate what it reads; in a system dialog and on the lock screen it only moves the
//! focus – the press there stays the person's own. Keys with its own modifiers go to it and to
//! no app; of every other key it learns only that one was pressed.

use super::tree::Scope;
use super::{ClientId, State, SurfaceKey};
use ultar_hal::KeyState;
use ultar_surface::proto::{
    ErrorCode, Event, LookOutcome, Modifiers, Rights, Role, TreeAction, TreeEnd, TreeEvent,
};

/// Shortest time between two trees for the screen reader.
pub const READER_MS: u64 = 60;
/// Unsent bytes at which the screen reader gets no new tree: it does not keep up.
const READER_QUEUE: usize = 1 << 20;
/// Linux code of the S key: Super+Alt+S switches the screen reader on and off.
const KEY_S: u16 = 31;

/// The screen reader while it reads.
#[derive(Debug)]
pub(super) struct Reader {
    pub(super) client: ClientId,
    keys: Modifiers,
    /// The surface it reads; the first tree of it has the number `since`.
    target: Option<SurfaceKey>,
    since: u32,
    /// The target was chosen (nothing to read is a choice too).
    begun: bool,
    /// The target's app tells no trees.
    mute: bool,
    /// The next tree is asked for from then on.
    next_at: u64,
}

impl Reader {
    /// The app told a tree to its end, or that it has none.
    pub(super) fn told(&mut self, now: u64, end: TreeEnd) {
        self.next_at = now + READER_MS;
        self.mute = end == TreeEnd::NoTree;
    }

    /// When the next tree is asked for (`None`: nothing to read, or an app without trees).
    pub(super) fn due(&self) -> Option<u64> {
        (self.target.is_some() && !self.mute).then_some(self.next_at)
    }
}

impl State {
    /// `TreeRequest::Watch`: the screen reader begins or ends.
    pub(super) fn watch_trees(
        &mut self,
        client: ClientId,
        on: bool,
        keys: Modifiers,
    ) -> Result<(), ErrorCode> {
        self.require(client, Rights::SCREEN_READER)?;
        let other = |r: &Reader| r.client != client;
        if !on && self.session.trees.reader.as_ref().is_some_and(other) {
            return Ok(());
        }
        self.session.trees.asked.retain(|a| a.ask != 0);
        self.session.trees.reader = on.then_some(Reader {
            client,
            keys,
            target: None,
            since: 0,
            begun: false,
            mute: false,
            next_at: 0,
        });
        Ok(())
    }

    /// The screen reader operates a node of what it reads.
    pub(super) fn read_act(
        &mut self,
        client: ClientId,
        tree: u32,
        (node, part): (u64, Option<u32>),
        act: TreeAction,
    ) -> Result<(), ErrorCode> {
        self.require(client, Rights::SCREEN_READER)?;
        let reader = self.session.trees.reader.as_ref();
        let target = reader
            .filter(|r| r.client == client && tree >= r.since)
            .and_then(|r| r.target);
        // What it read before is not under its cursor any more: nothing happens.
        let Some(key) = target.filter(|key| self.text_target() == Some(*key)) else {
            return Ok(());
        };
        let own = matches!(
            self.surface(key).map(|s| s.role),
            Some(Role::SystemDialog | Role::Lock)
        );
        let act = if own && act == TreeAction::Press {
            TreeAction::Focus
        } else {
            act
        };
        let serial = self.user_serial(key.client);
        self.send(
            key.client,
            Event::Tree(TreeEvent::Act {
                surface: key.surface,
                node,
                part,
                act,
                serial,
            }),
        );
        Ok(())
    }

    /// The screen reader follows the keys: another surface is told at once, the same one when
    /// it changed.
    pub(super) fn follow_keys(&mut self) {
        let target = self.text_target();
        let waits = self.session.trees.asked.iter().any(|a| a.ask == 0);
        let Some(reader) = &mut self.session.trees.reader else {
            return;
        };
        let (client, scope) = (reader.client, (0, Scope::All));
        if !reader.begun || reader.target != target {
            (reader.begun, reader.target, reader.mute) = (true, target, false);
            self.session.trees.asked.retain(|a| a.ask != 0);
            let since = self.session.trees.count.wrapping_add(1).max(1);
            let tells = match target {
                Some(key) => self.ask_tree((key, client), scope, false, u64::MAX),
                None => {
                    let outcome = LookOutcome::Nothing;
                    let nothing = Event::Tree(TreeEvent::Done { ask: 0, outcome });
                    self.send(client, nothing);
                    true
                }
            };
            if let Some(reader) = &mut self.session.trees.reader {
                (reader.since, reader.mute) = (since, !tells);
            }
            return;
        }
        let Some(key) = target.filter(|_| !waits && !reader.mute && reader.next_at <= self.now)
        else {
            return;
        };
        let unsent = self.clients.get(&client).map_or(0, |c| c.conn.pending());
        if unsent > READER_QUEUE {
            reader.next_at = self.now + READER_MS;
            return;
        }
        self.ask_tree((key, client), scope, true, u64::MAX);
    }

    /// Keys of the screen reader: Super+Alt+S (on and off: whenever one is connected, locked or
    /// not) and, while it reads, the keys with its own modifiers (Shift may be added). Of every
    /// other key press it learns only that there was one. True if the key was used; the secure
    /// attention keys never are.
    pub(super) fn reader_key(&mut self, code: u16, state: KeyState, held: Modifiers) -> bool {
        if state == KeyState::Repeated && self.session.trees.held == Some(code) {
            self.send_reader_key(code, held);
            return true;
        }
        if state != KeyState::Pressed || self.is_attention(code) {
            return false;
        }
        let modifiers = held.0 & !Modifiers::CAPS_LOCK;
        let keys = self.session.trees.reader.as_ref().map(|r| r.keys.0);
        let switch = code == KEY_S && modifiers == Modifiers::SUPER | Modifiers::ALT;
        let own = |keys: u8| keys != 0 && modifiers | Modifiers::SHIFT == keys | Modifiers::SHIFT;
        let plain = crate::keymap::modifier_bit(code).is_none();
        if plain && (switch || keys.is_some_and(own)) {
            if !self.send_reader_key(code, held) {
                return false;
            }
            self.session.trees.held = Some(code);
            self.session.swallowed.push(code);
            self.keyboard.layout_chord = false;
            self.session.shell.super_tap_used();
            return true;
        }
        if keys.is_some() {
            self.send_reader_key(0, Modifiers::default());
        }
        false
    }

    /// Sends a key to the screen reader: the one that reads, else any that is connected.
    fn send_reader_key(&mut self, code: u16, modifiers: Modifiers) -> bool {
        let reads = self.session.trees.reader.as_ref().map(|r| r.client);
        let there = || {
            let mut clients = self.clients.iter();
            clients
                .find(|(_, c)| c.hello && c.rights.contains(Rights::SCREEN_READER))
                .map(|(&id, _)| id)
        };
        let Some(client) = reads.or_else(there) else {
            return false;
        };
        let serial = self.next_serial();
        self.send(
            client,
            Event::Tree(TreeEvent::Key {
                code,
                modifiers,
                serial,
            }),
        );
        true
    }
}
