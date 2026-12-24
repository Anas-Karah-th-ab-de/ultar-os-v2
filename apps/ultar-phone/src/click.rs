//! Every clickable element of the phone and its action name in `docs/referenz/CLICKS.md`.
#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]

use ultar_bus::messages::call::Output;

/// A window operation the platform carries out.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WindowOp {
    /// `win.min`.
    Minimize,
    /// `win.max`.
    Maximize,
    /// `win.close`.
    Close,
}

/// What a click on an element of the phone means.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Click {
    /// `account.copy`.
    CopyNumber,
    /// `win.min` / `win.max` / `win.close`.
    Window(WindowOp),
    /// `phone.way` (0 = Ultar number, 1 = mobile network).
    Way,
    /// `phone.number`.
    Number,
    /// `phone.backspace`.
    Backspace,
    /// `phone.suggest`.
    Suggest,
    /// `phone.digit` (the key).
    Digit(char),
    /// `phone.call.video`.
    CallVideo,
    /// `phone.call`.
    Call,
    /// `phone.filter`.
    Filter,
    /// `phone.settings`.
    Settings,
    /// `phone.callback` (history entry id).
    Callback(u32),
    /// `phone.entry.more` (history entry id).
    EntryMore(u32),
    /// `phone.accept` (answer; another call is held).
    Accept(u32),
    /// `phone.decline`.
    Decline(u32),
    /// `phone.decline.msg`.
    DeclineMessage(u32),
    /// Answer a waiting call and end the current one (second incoming call).
    AcceptEnd(u32),
    /// `phone.mute`.
    Mute,
    /// `phone.output`.
    Output,
    /// `phone.keypad`.
    Keypad,
    /// `phone.hold`.
    Hold(u32),
    /// Swap the active and the held call (resume the held one).
    Swap(u32),
    /// `phone.video`.
    Video(u32),
    /// `phone.camera`.
    Camera(u32),
    /// `phone.share`.
    Share(u32),
    /// `phone.hangup`.
    Hangup(u32),
    /// "Call again" on the notice of an ended call.
    Again,
    /// Compact page tabs (dial pad / history).
    Page,
    /// A ready message of the "decline with message" dialog (index).
    Text(usize),
    /// Closes the open dialog or sheet.
    CloseDialog,
    /// Shows the person's contacts beside the dial pad (wide surfaces; the compact
    /// surface has a tab for them).
    Contacts,
    /// Chooses the contact (its id): its card shows (`phone.contacts.open`).
    ContactOpen(u64),
    /// Compact: back from the card of a contact to the list.
    ContactClose,
    /// A video call to the contact (its id) from its card (`phone.call.video`).
    ContactVideo(u64),
    /// Asks whether the contact (its id) shall be removed, from its card
    /// (`phone.contacts.remove`).
    ContactForget(u64),
    /// The search field above the contacts.
    ContactSearch,
    /// Opens the form for a new contact.
    ContactAdd,
    /// Calls the contact (its id).
    ContactCall(u64),
    /// Opens the form of the contact (its id).
    ContactEdit(u64),
    /// The name field of the contact form.
    ContactName,
    /// The number field of the contact form.
    ContactNumber,
    /// Stores the contact form.
    ContactSave,
    /// Asks whether the contact of the form shall be removed.
    ContactRemove,
    /// Removes the contact (its id) after the question.
    ContactRemoveConfirm(u64),
    /// Settings: the ringtone (a select).
    RingTone,
    /// Settings: hear the chosen ringtone for a moment.
    RingTest,
    /// Settings: who rings while "Do not disturb" is on (a select).
    RingQuiet,
    /// Settings: ring on the person's other devices too (a switch).
    RingOthers,
    /// Settings: vibrate while a call rings (a switch, only on a device with a motor).
    RingVibrate,
    /// Settings: set the blocked number at this place of the list free.
    Unblock(usize),
    /// Settings: the field for a number to block.
    BlockNumber,
    /// Settings: block the number typed in the field.
    BlockAdd,
    /// Settings: the app's rights and notifications in Settings.
    AppRights,
}

impl Click {
    /// Action name of `docs/referenz/CLICKS.md` (`None` for elements the boards do not show).
    pub fn action(self) -> Option<&'static str> {
        Some(match self {
            Click::CopyNumber => "account.copy",
            Click::Window(WindowOp::Minimize) => "win.min",
            Click::Window(WindowOp::Maximize) => "win.max",
            Click::Window(WindowOp::Close) => "win.close",
            Click::Way => "phone.way",
            Click::Number => "phone.number",
            Click::Backspace => "phone.backspace",
            Click::Suggest => "phone.suggest",
            Click::Digit(_) => "phone.digit",
            Click::CallVideo => "phone.call.video",
            Click::Call => "phone.call",
            Click::Filter => "phone.filter",
            Click::Settings => "phone.settings",
            Click::Callback(_) => "phone.callback",
            Click::EntryMore(_) => "phone.entry.more",
            Click::Accept(_) => "phone.accept",
            Click::Decline(_) => "phone.decline",
            Click::DeclineMessage(_) => "phone.decline.msg",
            Click::Mute => "phone.mute",
            Click::Output => "phone.output",
            Click::Keypad => "phone.keypad",
            Click::Hold(_) => "phone.hold",
            Click::Video(_) => "phone.video",
            Click::Camera(_) => "phone.camera",
            Click::Share(_) => "phone.share",
            Click::Hangup(_) => "phone.hangup",
            Click::Page => "phone.tab",
            Click::ContactSearch => "phone.contacts.search",
            Click::ContactAdd => "phone.contacts.add",
            Click::ContactOpen(_) => "phone.contacts.open",
            Click::ContactCall(_) => "phone.contacts.call",
            Click::ContactVideo(_) => "phone.call.video",
            Click::ContactEdit(_) => "phone.contacts.edit",
            Click::ContactForget(_) => "phone.contacts.remove",
            _ => return None,
        })
    }
}

/// Menu item identifiers of the history entry menu.
pub mod menu {
    /// Create contact.
    pub const CONTACT: u32 = 1;
    /// Block number.
    pub const BLOCK: u32 = 2;
    /// Delete entry.
    pub const DELETE: u32 = 3;
    /// Delete the whole history.
    pub const CLEAR: u32 = 4;
    /// First identifier of the output menu (plus the output's index in [`super::OUTPUTS`]).
    pub const OUTPUT: u32 = 10;
}

/// Outputs in menu order.
pub const OUTPUTS: [Output; 4] = [
    Output::Earpiece,
    Output::Speaker,
    Output::Headset,
    Output::Bluetooth,
];

/// The keys of the dial pad in board order.
pub const KEYS: [char; 12] = ['1', '2', '3', '4', '5', '6', '7', '8', '9', '*', '0', '#'];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_board_action_has_a_click() {
        let names: Vec<_> = [
            Click::CopyNumber,
            Click::Window(WindowOp::Minimize),
            Click::Window(WindowOp::Maximize),
            Click::Window(WindowOp::Close),
            Click::Way,
            Click::Number,
            Click::Backspace,
            Click::Suggest,
            Click::Digit('1'),
            Click::CallVideo,
            Click::Call,
            Click::Filter,
            Click::Settings,
            Click::Callback(1),
            Click::EntryMore(1),
            Click::Accept(1),
            Click::Decline(1),
            Click::DeclineMessage(1),
            Click::Mute,
            Click::Output,
            Click::Keypad,
            Click::Hold(1),
            Click::Video(1),
            Click::Camera(1),
            Click::Share(1),
            Click::Hangup(1),
        ]
        .iter()
        .filter_map(|c| c.action())
        .collect();
        assert_eq!(names.len(), 26);
        assert_eq!(Click::Again.action(), None);
        assert_eq!(Click::Swap(1).action(), None);
        // the contacts (boards PhoneContacts, CompactContacts)
        let contacts: Vec<_> = [
            Click::Page,
            Click::ContactSearch,
            Click::ContactAdd,
            Click::ContactOpen(1),
            Click::ContactCall(1),
            Click::ContactVideo(1),
            Click::ContactEdit(1),
            Click::ContactForget(1),
        ]
        .iter()
        .filter_map(|c| c.action())
        .collect();
        assert_eq!(contacts.len(), 8);
        // the form's own buttons and the way back on a phone are not on the boards
        assert_eq!(Click::ContactRemove.action(), None);
        assert_eq!(Click::ContactClose.action(), None);
        assert_eq!(Click::Contacts.action(), None);
        assert_eq!(KEYS.len(), 12);
    }
}
