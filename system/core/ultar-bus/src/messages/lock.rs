//! Contract of the lock screen `ultar-lock`: locking on request (the shell's
//! "Lock" button). Unlocking has no call – only the lock screen itself lifts
//! the lock in the compositor after checking the password.
//!
//! Whether the session is locked is the topic `lock.state` (retained): the lock
//! screen publishes it whenever the compositor tells it that the session locked or
//! unlocked. Services that must not act for a person who is not there (the helper,
//! voice control) follow it; until they heard it, the state is unknown.

use crate::message::{Call, Message, Topic};
use serde::{Deserialize, Serialize};

/// Name of the service on the bus.
pub const SERVICE: &str = "lock";

/// `lock.lock` – locks the session now.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Lock {}

/// Answer to [`Lock`].
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct LockReply {
    /// The lock surface is shown (the compositor locks with its first frame).
    pub locked: bool,
}

impl Message for Lock {
    const VERSION: u16 = 1;
}

impl Message for LockReply {
    const VERSION: u16 = 1;
}

/// `lock.state` – the session is locked or not (retained; published by the lock
/// screen on every lock and unlock the compositor reports).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct LockStatus {
    /// The session is locked.
    pub locked: bool,
}

impl Message for LockStatus {
    const VERSION: u16 = 1;
}

impl Topic for LockStatus {
    const TOPIC: &'static str = "lock.state";
    const RETAINED: bool = true;
}

impl Call for Lock {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "lock";
    type Reply = LockReply;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::{decode, encode};

    #[test]
    fn lock_round_trips() {
        let r = LockReply { locked: true };
        assert_eq!(decode::<LockReply>(&encode(&r).unwrap()).unwrap(), r);
        assert_eq!(decode::<Lock>(&encode(&Lock {}).unwrap()).unwrap(), Lock {});
        let s = LockStatus { locked: true };
        assert_eq!(decode::<LockStatus>(&encode(&s).unwrap()).unwrap(), s);
        assert_eq!(LockStatus::TOPIC, "lock.state");
    }
}
