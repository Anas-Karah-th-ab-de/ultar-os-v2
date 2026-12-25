//! Contract of the screen reader (`ultar-reader`, OFFEN-PLAN 1.5, 1.9;
//! `docs/archiv/integration/ultar-reader.md`): whether it reads and whether it has a voice. It is
//! switched on and off by the setting [`SETTING`] and by Super+Alt+S; there is nothing to call.
//!
//! | Name | Kind | Retained | Owner |
//! |---|---|---|---|
//! | `reader.state` | topic | yes | on or off, and whether there is a speech output |

use crate::message::{Message, Topic};
use serde::{Deserialize, Serialize};

/// Name of the service on the bus.
pub const SERVICE: &str = "reader";
/// The setting that switches it on.
pub const SETTING: &str = "accessibility.screen_reader";
/// The setting of its speed in percent.
pub const RATE: &str = "accessibility.reader_rate";

/// `reader.state` – the screen reader now (retained).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ReaderState {
    /// It reads.
    pub on: bool,
    /// The speech output (package `espeak-ng`) is on this device; without it nothing is heard.
    pub voice: bool,
}

impl Message for ReaderState {
    const VERSION: u16 = 1;
}

impl Topic for ReaderState {
    const TOPIC: &'static str = "reader.state";
    const RETAINED: bool = true;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::{decode, encode};

    #[test]
    fn the_state_round_trips() {
        let s = ReaderState {
            on: true,
            voice: false,
        };
        assert_eq!(decode::<ReaderState>(&encode(&s).unwrap()).unwrap(), s);
        assert_eq!(ReaderState::TOPIC, "reader.state");
    }
}
