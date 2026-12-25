//! nl80211: what the card does beside connecting (OFFEN-PLAN 4.3e). Saving power has a command
//! there; that the card keeps to the rules of the country its firmware names is a switch of this
//! kernel only (Linux always does), so it goes as a vendor command.

use super::{find, le_u32, Answer, Msg, Reply, EINVAL, EOPNOTSUPP, NL80211_ID};
use crate::drivers::wlan as card;
use alloc::vec::Vec;

/// Commands.
mod cmd {
    pub const SET_POWER_SAVE: u8 = 61;
    pub const GET_POWER_SAVE: u8 = 62;
    pub const VENDOR: u8 = 103;
}

/// Attributes.
mod attr {
    pub const IFINDEX: u16 = 3;
    pub const PS_STATE: u16 = 93;
    pub const VENDOR_ID: u16 = 195;
    pub const VENDOR_SUBCMD: u16 = 196;
    pub const VENDOR_DATA: u16 = 197;
}

/// Ultar's number for its own commands: one that is given to nobody (the bit for "locally
/// administered" is set). `ultar-hal-netlink` uses the same.
const ULTAR: u32 = 0x02_554c;
/// Its command for the rules of the country; data: 1 on, 0 off.
const COUNTRY_RULES: u32 = 1;

/// A switch: 0 or 1.
fn switch(v: u32) -> Result<bool, i32> {
    match v {
        0 => Ok(false),
        1 => Ok(true),
        _ => Err(EINVAL),
    }
}

/// One of these commands; `None`: another one.
pub(super) fn command(c: u8, a: &[u8], at: Answer, out: &mut Vec<u8>) -> Option<Result<Reply, i32>> {
    Some(match c {
        cmd::SET_POWER_SAVE => power(a),
        cmd::GET_POWER_SAVE => {
            Msg::genl(NL80211_ID, cmd::GET_POWER_SAVE, 0, at.seq, at.port)
                .u32(attr::IFINDEX, at.index)
                .u32(attr::PS_STATE, card::wished().save_power as u32)
                .finish(out);
            Ok(Reply::Ack)
        }
        cmd::VENDOR => vendor(a),
        _ => return None,
    })
}

fn power(a: &[u8]) -> Result<Reply, i32> {
    let save_power = switch(find(a, attr::PS_STATE).and_then(le_u32).ok_or(EINVAL)?)?;
    let wish = ultar_iwl_pcie::wish::Wish { save_power, ..card::wished() };
    card::wish(wish).map(|()| Reply::Ack).map_err(super::fail)
}

fn vendor(a: &[u8]) -> Result<Reply, i32> {
    let word = |t| find(a, t).and_then(le_u32);
    if (word(attr::VENDOR_ID), word(attr::VENDOR_SUBCMD)) != (Some(ULTAR), Some(COUNTRY_RULES)) {
        return Err(EOPNOTSUPP);
    }
    let on = find(a, attr::VENDOR_DATA).filter(|d| d.len() == 1).ok_or(EINVAL)?;
    let country = switch(u32::from(on[0]))?;
    let wish = ultar_iwl_pcie::wish::Wish { country, ..card::wished() };
    card::wish(wish).map(|()| Reply::Ack).map_err(super::fail)
}
