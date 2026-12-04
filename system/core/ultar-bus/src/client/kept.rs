//! A retained topic a program keeps current by hand (a shell without a service session):
//! sent when its value changes, and again when the broker came back – a restarted broker
//! has forgotten what it retained.

use super::Client;
use crate::message::Topic;

/// The last value of one retained topic and whether the broker of now has it.
#[derive(Debug)]
pub struct Kept<T> {
    value: Option<T>,
    /// The connection the value was sent on ([`Client::generation`]); `0`: not sent.
    sent: u64,
}

impl<T> Default for Kept<T> {
    fn default() -> Self {
        Self {
            value: None,
            sent: 0,
        }
    }
}

impl<T: Topic + PartialEq> Kept<T> {
    /// The value is `value` now: sent if it differs from the last one. Returns whether it
    /// went out (for tests and logs).
    pub fn set(&mut self, client: &Client, value: T) -> bool {
        if self.value.as_ref() != Some(&value) {
            self.value = Some(value);
            self.sent = 0;
        }
        self.flush(client)
    }

    /// Sends the value if the broker of now does not have it: it changed while there was
    /// no connection, or the connection is a new one. Cheap enough for every turn of a
    /// loop: one comparison while nothing is due. Never waits for the broker.
    pub fn flush(&mut self, client: &Client) -> bool {
        let generation = client.generation();
        let Some(value) = self.value.as_ref().filter(|_| self.sent != generation) else {
            return false;
        };
        let went = client.publish_unconfirmed(value).is_ok();
        if went {
            self.sent = generation;
        }
        went
    }
}
