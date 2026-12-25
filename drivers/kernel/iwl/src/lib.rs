//! # ultar-iwl - Intel Wi-Fi as pure logic
//!
//! **Area:** drivers, kernel part. The Ultar kernel's Intel Wi-Fi driver
//! (`kernel/ultar-kern/src/drivers/iwl_*.rs`) is split in two:
//!
//! * this crate: everything that can be written without touching hardware - the payloads of the
//!   firmware commands the MLD firmware (`iwlwifi-gl-c0-fm-c0-c107.ucode` and relatives) expects
//!   after it is up ([`cmd`]), the IEEE 802.11 frames a station sends and receives while it scans,
//!   authenticates, associates and moves data ([`frame`]), and the packets the firmware hands back:
//!   command answers, notifications, received frames with their descriptor, transmit results
//!   and block acknowledgements ([`rx`]); block acknowledgement on the receiving side - the ADDBA
//!   answer and the reorder buffer - and the bookkeeping of the transmit queues ([`ba`]); the
//!   replay and repetition checks of received data ([`guard`]); the station's power state
//!   ([`power`]); the rules of the country ([`regulatory`]); the commands and frames of an access
//!   point ([`ap`]);
//! * the kernel module: PCI, DMA rings, firmware load, polling, the network interface and nl80211.
//!
//! Hardware: Intel BE200 (8086:272b, "gl" MAC with "fm" radio). Reference for every byte layout:
//! a trace of Linux' `iwlwifi`/`iwlmld` driver connecting the same card to a WPA2/WPA3 access
//! point (30.11.2026, bpftrace on the `iwlwifi_dev_hcmd`/`_rx`/`_tx` trace points) and the
//! structure descriptions of the open Linux driver. No code was copied; the tests check the
//! builders against the traced bytes.
//!
//! Rates: legacy (802.11a/g), 802.11n ([`ht`], 20/40 MHz) and 802.11ac ([`vht`], up to 80 MHz in
//! the 5 GHz band), each derived from the access point's elements. 802.11ax (HE) is not announced.
//!
//! Everything is `no_std` with `alloc`, without `unsafe`.
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

extern crate alloc;

pub mod ap;
pub mod ba;
pub mod cmd;
pub mod frame;
pub mod guard;
pub mod he;
pub mod ht;
pub mod power;
pub mod regulatory;
pub mod rx;
pub mod vht;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_ap;
#[cfg(test)]
mod tests_ba;

/// A 6-byte hardware address.
pub type Mac = [u8; 6];

/// The two bands the first stage uses (6 GHz needs the access point's 6 GHz rules first).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Band {
    /// 2.4 GHz, channels 1-14.
    B24,
    /// 5 GHz, channels 32-177.
    B5,
}

impl Band {
    /// Band of a channel number (2.4 GHz up to 14, 5 GHz above).
    pub fn of_channel(ch: u8) -> Band {
        if ch <= 14 {
            Band::B24
        } else {
            Band::B5
        }
    }

    /// The firmware's band number (`PHY_BAND_24` = 1, `PHY_BAND_5` = 0).
    pub fn fw(self) -> u8 {
        match self {
            Band::B24 => 1,
            Band::B5 => 0,
        }
    }
}

/// Centre frequency in MHz of a channel number.
pub fn freq_mhz(ch: u8) -> u32 {
    match ch {
        14 => 2484,
        1..=13 => 2407 + 5 * ch as u32,
        _ => 5000 + 5 * ch as u32,
    }
}

/// Channel number of a centre frequency in MHz (`None`: not a 2.4 or 5 GHz channel).
pub fn channel_of(freq: u32) -> Option<u8> {
    match freq {
        2484 => Some(14),
        2412..=2472 if (freq - 2407).is_multiple_of(5) => Some(((freq - 2407) / 5) as u8),
        5160..=5885 if freq.is_multiple_of(5) => Some(((freq - 5000) / 5) as u8),
        _ => None,
    }
}

/// Channels the first stage scans: 2.4 GHz 1-13, 5 GHz UNII-1 to UNII-3. The firmware applies the
/// regulatory rules of the country it was told (`MCC_UPDATE`) and stays passive where it must.
pub const SCAN_CHANNELS: [u8; 38] = [
    1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 36, 40, 44, 48, 52, 56, 60, 64, 100, 104, 108, 112, 116, 120, 124, 128,
    132, 136, 140, 144, 149, 153, 157, 161, 165,
];

/// Whether a 5 GHz channel needs radar detection (DFS): only listening, no probing, there.
pub fn dfs(ch: u8) -> bool {
    (52..=144).contains(&ch)
}

pub(crate) fn put16(b: &mut [u8], o: usize, v: u16) {
    b[o..o + 2].copy_from_slice(&v.to_le_bytes());
}

pub(crate) fn put32(b: &mut [u8], o: usize, v: u32) {
    b[o..o + 4].copy_from_slice(&v.to_le_bytes());
}

pub(crate) fn put64(b: &mut [u8], o: usize, v: u64) {
    b[o..o + 8].copy_from_slice(&v.to_le_bytes());
}

pub(crate) fn get16(b: &[u8], o: usize) -> u16 {
    b.get(o..o + 2).map_or(0, |x| u16::from_le_bytes([x[0], x[1]]))
}

pub(crate) fn get32(b: &[u8], o: usize) -> u32 {
    b.get(o..o + 4).map_or(0, |x| u32::from_le_bytes([x[0], x[1], x[2], x[3]]))
}
