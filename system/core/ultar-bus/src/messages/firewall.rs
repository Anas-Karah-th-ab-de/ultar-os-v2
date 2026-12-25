//! Contract of the kernel's barrier as the network service reads it (`net.firewall`,
//! retained; owner `ultar-netd`, the one service with the right to read it). ultar-init folds
//! it into `security.state` ([`super::security`]); nothing else needs it.
//!
//! | Name | Kind | Retained | Owner |
//! |---|---|---|---|
//! | `net.firewall` | topic | yes | `ultar-netd` |

use crate::message::{Message, Topic};
use serde::{Deserialize, Serialize};

/// Most open ports counted (a longer list is a fault of its own).
pub const MAX_OPEN: u16 = 1024;

/// `net.firewall` – the barrier now.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct FirewallState {
    /// The barrier is up and refuses what is not opened (`standard: alles zu`).
    pub up: bool,
    /// Ports opened in it (the mesh's included), at most [`MAX_OPEN`].
    pub open: u16,
}

impl FirewallState {
    /// Reads the kernel's `/proc/ultar/firewall` text; `None`: not that text (another kernel,
    /// a format this service does not know – then nothing is claimed).
    pub fn parse(text: &str) -> Option<FirewallState> {
        let mut lines = text.lines().map(str::trim);
        let up = lines.next()? == "standard: alles zu";
        let open = lines.filter(|l| l.starts_with("offen ")).count();
        let open = u16::try_from(open).unwrap_or(MAX_OPEN).min(MAX_OPEN);
        Some(FirewallState { up, open })
    }

    /// Proven closed: up, and no port open.
    pub fn closed(&self) -> bool {
        self.up && self.open == 0
    }
}

impl Message for FirewallState {
    const VERSION: u16 = 1;
}

impl Topic for FirewallState {
    const TOPIC: &'static str = "net.firewall";
    const RETAINED: bool = true;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_kernel_text_is_read_strictly() {
        let closed = "standard: alles zu\nping aus\nverworfen 12\n";
        let state = FirewallState::parse(closed).unwrap();
        assert!(state.closed());
        let mesh = "offen tcp 47810 nutzer 833\noffen udp 47810 nutzer 833\n";
        let open = format!("standard: alles zu\noffen tcp 22\n{mesh}ping an\n");
        let state = FirewallState::parse(&open).unwrap();
        assert_eq!(state, FirewallState { up: true, open: 3 });
        assert!(!state.closed());
        assert_eq!(FirewallState::parse(""), None);
        assert!(!FirewallState::parse("standard: alles offen\n")
            .unwrap()
            .closed());
    }
}
