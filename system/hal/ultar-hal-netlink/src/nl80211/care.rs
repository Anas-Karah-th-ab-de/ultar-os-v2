//! What a card does beside connecting: saving power, and keeping to the rules of the country its
//! firmware names.

use super::{attr, Nl80211};
use crate::attr::{get_u32, Builder, F_REQUEST};
use crate::genl::split;
use crate::socket::CHANGE;
use crate::NetError;

/// Commands.
mod cmd {
    pub const SET_POWER_SAVE: u8 = 61;
    pub const GET_POWER_SAVE: u8 = 62;
    pub const VENDOR: u8 = 103;
}

/// Attributes.
mod own {
    pub const PS_STATE: u16 = 93;
    pub const VENDOR_ID: u16 = 195;
    pub const VENDOR_SUBCMD: u16 = 196;
    pub const VENDOR_DATA: u16 = 197;
}

/// The Ultar kernel's own commands (`genl/wish.rs`): a number given to nobody, and the switch for
/// the rules of the country.
const ULTAR: u32 = 0x02_554c;
const COUNTRY_RULES: u32 = 1;

fn power(b: Builder, ifindex: u32, on: bool) -> Builder {
    b.u32(attr::IFINDEX, ifindex)
        .u32(own::PS_STATE, u32::from(on))
}

fn country(b: Builder, ifindex: u32, on: bool) -> Builder {
    b.u32(attr::IFINDEX, ifindex)
        .u32(own::VENDOR_ID, ULTAR)
        .u32(own::VENDOR_SUBCMD, COUNTRY_RULES)
        .attr(own::VENDOR_DATA, &[u8::from(on)])
}

/// The answer to [`cmd::GET_POWER_SAVE`].
fn saving(payload: &[u8]) -> Option<bool> {
    let (_, a) = split(payload).ok()?;
    Some(get_u32(a, own::PS_STATE)? == 1)
}

impl Nl80211 {
    /// The station dozes between the beacons, or stays awake.
    pub fn save_power(&mut self, ifindex: u32, on: bool) -> Result<(), NetError> {
        let m = power(self.msg(cmd::SET_POWER_SAVE, CHANGE), ifindex, on);
        self.socket.change(m)
    }

    /// Whether it does.
    pub fn saves_power(&mut self, ifindex: u32) -> Result<bool, NetError> {
        let m = self.msg(cmd::GET_POWER_SAVE, F_REQUEST);
        let answers = self.socket.request(m.u32(attr::IFINDEX, ifindex))?;
        let state = answers.iter().find_map(|a| saving(a));
        state.ok_or(NetError::Unavailable)
    }

    /// The card keeps to the rules of the country its firmware names. A switch of the Ultar
    /// kernel; any other refuses the command (Linux always keeps to them).
    pub fn follow_country(&mut self, ifindex: u32, on: bool) -> Result<(), NetError> {
        let m = country(self.msg(cmd::VENDOR, CHANGE), ifindex, on);
        self.socket.change(m)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::attr::{attrs, messages};

    fn body(add: impl FnOnce(Builder) -> Builder) -> Vec<u8> {
        let bytes = add(Builder::new(30, 0).raw(&[1, 1, 0, 0])).finish(0);
        let m = messages(&bytes).next().unwrap().unwrap();
        m.payload.to_vec()
    }

    #[test]
    fn what_goes_to_the_kernel() {
        let b = body(|b| power(b, 4, true));
        assert_eq!(b[4..], [8, 0, 3, 0, 4, 0, 0, 0, 8, 0, 93, 0, 1, 0, 0, 0]);
        assert_eq!(saving(&b), Some(true));
        assert_eq!(saving(&body(|b| power(b, 4, false))), Some(false));
        assert_eq!((saving(&body(|b| b)), saving(&[1])), (None, None));

        let b = body(|b| country(b, 4, true));
        let (_, a) = split(&b).unwrap();
        let all: Vec<_> = attrs(a).map(|(k, v)| (k, v.to_vec())).collect();
        let want = [
            (3, vec![4, 0, 0, 0]),
            (195, vec![0x4c, 0x55, 0x02, 0]),
            (196, vec![1, 0, 0, 0]),
            (197, vec![1]),
        ];
        assert_eq!(all, want);
    }
}
