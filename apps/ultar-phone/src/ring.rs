//! The phone's own settings behind the gear (docs/ui/CLICKS.md `phone.settings`): the
//! ringtone with a short test, whether a ringing call vibrates (only on a device with a
//! motor), who may ring while "Do not disturb" is on, whether the person's other devices ring
//! too, and the blocked numbers (set free or block one more).
//! The call service keeps all of it (`call.prefs`, `call.set_prefs`, `call.ring_test`,
//! `call.blocked`, `call.block`); a change takes effect at once, as on other phones. The
//! app's rights and notifications stay in Settings (one button there).
#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]

use crate::app::PhoneApp;
use crate::click::Click;
use crate::model::Dialog;
use crate::port::{CallPort, Host, Request};
use ultar_bus::messages::call::{Block, PhonePrefs, QuietCalls, RingTest, RingTone, SetPrefs};
use ultar_ui::event::ActionKind;
use ultar_ui::ui::NodeId;

/// Longest number the block field takes (the call service checks the number itself).
pub const NUMBER_LIMIT: usize = 32;

/// What the settings dialog shows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RingSettings {
    /// How calls ring.
    pub prefs: PhonePrefs,
    /// The device has a vibration motor (the switch "Vibrate when ringing" shows).
    pub can_vibrate: bool,
    /// The blocked numbers, oldest first.
    pub blocked: Vec<String>,
    /// The number typed to be blocked.
    pub typed: String,
}

/// Label key of a ringtone.
pub fn tone_key(tone: RingTone) -> &'static str {
    match tone {
        RingTone::Classic => "phone.ring.tone.classic",
        RingTone::Soft => "phone.ring.tone.soft",
        RingTone::Digital => "phone.ring.tone.digital",
        RingTone::Silent => "phone.ring.tone.silent",
    }
}

/// Label key of a "Do not disturb" choice.
pub fn quiet_key(quiet: QuietCalls) -> &'static str {
    match quiet {
        QuietCalls::Nobody => "phone.ring.quiet.nobody",
        QuietCalls::Repeated => "phone.ring.quiet.repeated",
        QuietCalls::Everyone => "phone.ring.quiet.everyone",
    }
}

impl<P: CallPort, H: Host> PhoneApp<P, H> {
    /// The open settings dialog, if it is open.
    fn ring_mut(&mut self) -> Option<&mut RingSettings> {
        match self.model.dialog.as_mut() {
            Some(Dialog::Ring(r)) => Some(r),
            _ => None,
        }
    }

    /// Opens the settings dialog with what the call service keeps; a toast when it cannot
    /// be asked.
    pub(crate) fn open_ring(&mut self) -> bool {
        match self.port.ring_settings() {
            Ok((kept, blocked)) => {
                self.model.dialog = Some(Dialog::Ring(RingSettings {
                    prefs: kept.prefs,
                    can_vibrate: kept.can_vibrate,
                    blocked,
                    typed: String::new(),
                }));
            }
            Err(e) => self.report(e),
        }
        true
    }

    /// Asks the call service again (after a change of the list or a refused change).
    fn reload_ring(&mut self) {
        match self.port.ring_settings() {
            Ok((kept, blocked)) => {
                if let Some(r) = self.ring_mut() {
                    r.prefs = kept.prefs;
                    r.can_vibrate = kept.can_vibrate;
                    r.blocked = blocked;
                }
            }
            Err(e) => self.report(e),
        }
    }

    /// Carries out a click in the settings dialog; `None`: the click is not one of them.
    /// `Some(true)`: the tree must be rebuilt.
    pub(crate) fn ring_click(
        &mut self,
        node: NodeId,
        click: Click,
        kind: ActionKind,
    ) -> Option<bool> {
        let r = self.ring_mut().map(|r| r.prefs);
        Some(match (click, kind, r) {
            (Click::RingTone, ActionKind::Selected(i), Some(prefs)) => {
                let tone = RingTone::ALL.get(i).copied().unwrap_or_default();
                self.change(PhonePrefs { tone, ..prefs })
            }
            (Click::RingQuiet, ActionKind::Selected(i), Some(prefs)) => {
                let quiet = QuietCalls::ALL.get(i).copied().unwrap_or_default();
                self.change(PhonePrefs { quiet, ..prefs })
            }
            (Click::RingOthers, ActionKind::Toggled(on), Some(prefs)) => self.change(PhonePrefs {
                other_devices: on,
                ..prefs
            }),
            (Click::RingVibrate, ActionKind::Toggled(on), Some(prefs)) => {
                self.change(PhonePrefs {
                    vibrate: on,
                    ..prefs
                })
            }
            (Click::RingTest, ActionKind::Activated, Some(prefs)) => {
                self.send(Request::RingTest(RingTest { tone: prefs.tone }))
            }
            (Click::BlockNumber, ActionKind::TextChanged, Some(_)) => {
                let text = self.ui.text(node).map(str::to_owned).unwrap_or_default();
                let Some(r) = self.ring_mut() else {
                    return Some(false);
                };
                // rebuilt only when "Block" turns on or off
                let flips = r.typed.trim().is_empty() != text.trim().is_empty();
                r.typed = text;
                flips
            }
            (Click::BlockNumber, ActionKind::Submitted, Some(_))
            | (Click::BlockAdd, ActionKind::Activated, Some(_)) => self.block_typed(),
            (Click::Unblock(i), ActionKind::Activated, Some(_)) => self.unblock(i),
            (Click::AppRights, ActionKind::Activated, _) => {
                self.model.dialog = None;
                self.host.open_settings();
                true
            }
            (
                Click::RingTone
                | Click::RingQuiet
                | Click::RingOthers
                | Click::RingVibrate
                | Click::RingTest
                | Click::BlockNumber
                | Click::BlockAdd
                | Click::Unblock(_)
                | Click::AppRights,
                _,
                _,
            ) => false,
            _ => return None,
        })
    }

    /// Keeps `prefs` at the call service; shows them when it took them, what it keeps when
    /// it refused.
    fn change(&mut self, prefs: PhonePrefs) -> bool {
        match self.port.send(Request::SetPrefs(SetPrefs { prefs })) {
            Ok(_) => {
                if let Some(r) = self.ring_mut() {
                    r.prefs = prefs;
                }
            }
            Err(e) => {
                self.report(e);
                self.reload_ring();
            }
        }
        true
    }

    fn block_typed(&mut self) -> bool {
        let number = match self.ring_mut() {
            Some(r) => r.typed.trim().to_owned(),
            None => return false,
        };
        if number.is_empty() {
            return false;
        }
        let request = Request::Block(Block { number, on: true });
        if self.port.send(request).map_err(|e| self.report(e)).is_ok() {
            if let Some(r) = self.ring_mut() {
                r.typed.clear();
            }
        }
        self.reload_ring();
        true
    }

    fn unblock(&mut self, index: usize) -> bool {
        let Some(number) = self.ring_mut().and_then(|r| r.blocked.get(index).cloned()) else {
            return false;
        };
        let request = Request::Block(Block { number, on: false });
        if let Err(e) = self.port.send(request) {
            self.report(e);
        }
        self.reload_ring();
        true
    }
}
