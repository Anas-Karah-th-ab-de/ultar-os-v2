//! The sign of the person's own wish (`shell.sign`): a window that opens with it comes to the
//! front with the keyboard, one without it opens behind the window in use and the bar marks its
//! app (docs/archiv/integration/ultar-compositor.md). A click in an app gives the app its sign from the
//! compositor itself. For a person who asked in another way – the helper, the remote control of
//! the developer access, a button of an app's notification – the shell vouches: it asks the
//! compositor and hands the sign on. Both shells answer; the bus policy says who may ask, and an
//! app gets one only right after the person pressed a button of its notification.

use super::launcher::Start;
use super::shell_places::SERVICE;
use crate::message::{Call, Message};
use crate::Client;
use serde::{Deserialize, Serialize};
use std::time::Duration;

/// How long a start waits for its sign (a shell at rest looks at the bus twice a second).
const SIGN_TIME: Duration = Duration::from_millis(1_500);

/// `shell.sign` – a sign for the one window the person asked for just now.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Sign {}

/// Answer to [`Sign`].
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct SignReply {
    /// The compositor's activation token, good for one window and a short time
    /// ([`Start::activation_token`]); `None`: there is none now (the session is locked, or an
    /// app asked that the person did not turn to).
    pub token: Option<u64>,
}

impl Message for Sign {
    const VERSION: u16 = 1;
}

impl Message for SignReply {
    const VERSION: u16 = 1;
}

impl Call for Sign {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "sign";
    type Reply = SignReply;
}

impl Start {
    /// The same start with the shell's sign: the person asked for it just now. Without a shell,
    /// or without a sign from it, the app starts all the same – its window then opens behind the
    /// one in use.
    pub fn signed(mut self, client: &Client) -> Start {
        let reply = client.call(&Sign {}, SIGN_TIME);
        self.activation_token = reply.ok().and_then(|sign| sign.token);
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::{decode, encode};

    #[test]
    fn a_sign_round_trips() {
        for token in [None, Some(u64::MAX)] {
            let reply = SignReply { token };
            assert_eq!(
                decode::<SignReply>(&encode(&reply).unwrap()).unwrap(),
                reply
            );
        }
        assert_eq!(decode::<Sign>(&encode(&Sign {}).unwrap()).unwrap(), Sign {});
        assert_eq!((Sign::SERVICE, Sign::METHOD), ("shell", "sign"));
    }
}
