//! Sending a short message for the person (`send_text`, UI plan §3.4, S32): a dangerous
//! step. The system dialog names the receiver and the exact words before anything is sent;
//! without the person's yes nothing leaves the device.

use crate::toolbox::{done, BusTools, CALL_TIME};
use crate::tools::{Call, Outcome};
use std::time::Duration;
use ultar_bus::messages::call::{check_number, check_text, SendText, Way, ULTAR_PREFIX};
use ultar_bus::messages::launcher::PICK_CALL_SECONDS;

/// The tool of this file.
pub const SEND_TEXT: &str = "send_text";
/// What `send_file` tells when the launcher does not start the Files window (it starts no second
/// one while Files is open).
pub(crate) const FILES_BUSY: &str =
    "the Files window did not open; if Files is already open, the person closes it first";
/// How long `send_file` waits for the person's choice in the Files window.
pub(crate) const PICK_WAIT: Duration = Duration::from_secs(PICK_CALL_SECONDS);
/// Why a message is not even offered for confirmation.
const BAD_NUMBER: &str = "the number is not a phone number or an Ultar number";
const BAD_TEXT: &str = "the message is empty, too long or has control characters";

/// The way a number is reached: an Ultar number end to end, every other one by the SIM in
/// the first slot.
pub fn way(number: &str) -> Way {
    if number.starts_with(ULTAR_PREFIX) {
        Way::Ultar
    } else {
        Way::Cellular(1)
    }
}

/// Why `send_text` cannot work (`None`: it can, or it is another tool). Asked before the
/// person confirms: nobody confirms what cannot be sent.
pub fn refused(tool: &str, call: &Call) -> Option<&'static str> {
    if tool != SEND_TEXT {
        return None;
    }
    if check_number(call.arg("number")).is_err() {
        return Some(BAD_NUMBER);
    }
    check_text(call.arg("text")).err().map(|_| BAD_TEXT)
}

impl BusTools<'_> {
    /// `send_text`, only ever reached after the person confirmed (see `Toolbox::run`).
    pub(crate) fn run_send(&self, tool: &str, call: &Call) -> Option<Outcome> {
        if tool != SEND_TEXT {
            return None;
        }
        let number = call.arg("number");
        let send = SendText {
            way: way(number),
            number: number.to_owned(),
            text: call.arg("text").to_owned(),
        };
        Some(match self.client.call(&send, CALL_TIME) {
            Ok(_) => done(true, "sent"),
            Err(_) => done(false, "the message could not be sent"),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(number: &str, text: &str) -> Call {
        Call::new(SEND_TEXT, &[("number", number), ("text", text)])
    }

    #[test]
    fn a_message_is_checked_before_anybody_is_asked_and_the_dialog_names_all_of_it() {
        assert_eq!(refused("open_app", &call("", "")), None);
        assert_eq!(refused(SEND_TEXT, &call("hello", "hi")), Some(BAD_NUMBER));
        assert_eq!(refused(SEND_TEXT, &call("+963 944", " ")), Some(BAD_TEXT));
        let ok = call("+963 944 000", "I am late, start without me");
        assert_eq!(refused(SEND_TEXT, &ok), None);
        // the dialog names the receiver, then the exact words: the declared argument order
        let tool = crate::tools::find(SEND_TEXT).unwrap();
        assert_eq!(tool.args, ["number", "text"]);
        assert_eq!(way("UOS-1234"), Way::Ultar);
        assert_eq!(way("+49 30 1"), Way::Cellular(1));
    }
}
