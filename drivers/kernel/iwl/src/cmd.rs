//! Payloads of the firmware commands of the running (MLD) firmware.
//!
//! Every builder returns the bytes after the command header. Field offsets follow the structure
//! versions the c107 firmware announces (checked against the traced Linux payloads in the tests):
//! `MAC_CONTEXT_CONFIG_CMD` v4 (56 bytes on the wire), `LINK_CONTEXT_CONFIG_CMD` (208),
//! `STA_CONFIG_CMD` (112), `PHY_CONTEXT_CMD` v6 (32), `TLC_MNG_CONFIG_CMD` v6 (44),
//! `SCD_QUEUE_CONFIG_CMD` v3 (36), `SEC_KEY_CMD` v1 (80), `SESSION_PROTECTION_CMD` (24),
//! `SCAN_REQ_UMAC` v18 (1948).

use crate::{put16, put32, put64, Band, Mac};
use alloc::vec;
use alloc::vec::Vec;

/// A command: group and id. Commands of the old "legacy" group travel as `LONG_GROUP` (1) with the
/// wide header.
pub type Id = (u8, u8);

/// `TX_ANT_CONFIGURATION_CMD`.
pub const TX_ANT_CONFIG: Id = (0x1, 0x98);
/// `BT_CONFIG`.
pub const BT_CONFIG: Id = (0x1, 0x9b);
/// `SOC_CONFIGURATION_CMD`.
pub const SOC_CONFIG: Id = (0x2, 0x01);
/// `SHARED_MEM_CFG_CMD` (answer: the firmware's memory layout).
pub const SHARED_MEM_CFG: Id = (0x2, 0x00);
/// `SCAN_CFG_CMD`.
pub const SCAN_CFG: Id = (0x1, 0x0c);
/// `POWER_TABLE_CMD` (device power).
pub const POWER_TABLE: Id = (0x1, 0x77);
/// `MCC_UPDATE_CMD` (country code).
pub const MCC_UPDATE: Id = (0x1, 0xc8);
/// `MAC_CONFIG_CMD`.
pub const MAC_CONFIG: Id = (0x3, 0x08);
/// `LINK_CONFIG_CMD`.
pub const LINK_CONFIG: Id = (0x3, 0x09);
/// `STA_CONFIG_CMD`.
pub const STA_CONFIG: Id = (0x3, 0x0a);
/// `STA_REMOVE_CMD`.
pub const STA_REMOVE: Id = (0x3, 0x0c);
/// `SESSION_PROTECTION_CMD`.
pub const SESSION_PROTECTION: Id = (0x3, 0x05);
/// `PHY_CONTEXT_CMD`.
pub const PHY_CONTEXT: Id = (0x1, 0x08);
/// `TLC_MNG_CONFIG_CMD` (rate control).
pub const TLC_CONFIG: Id = (0x5, 0x0f);
/// `SCD_QUEUE_CONFIG_CMD` (transmit queue add/remove).
pub const SCD_QUEUE_CONFIG: Id = (0x5, 0x17);
/// `SEC_KEY_CMD`.
pub const SEC_KEY: Id = (0x5, 0x18);
/// `SCAN_REQ_UMAC`.
pub const SCAN_REQ: Id = (0x1, 0x0d);
/// `SCAN_ABORT_UMAC`.
pub const SCAN_ABORT: Id = (0x1, 0x0e);
/// `MCAST_FILTER_CMD`.
pub const MCAST_FILTER: Id = (0x1, 0xd0);
/// `TXPATH_FLUSH`: drop what still waits in the station's queues.
pub const TX_FLUSH: Id = (0x1, 0x1e);
/// `RX_BAID_ALLOCATION_CONFIG_CMD`: a block acknowledgement session for receiving (BAID).
pub const RX_BAID_CONFIG: Id = (0x5, 0x16);

/// Notifications (group, id) the driver reacts to.
pub mod notif {
    use super::Id;
    /// `REPLY_RX_MPDU_CMD`: a received frame with its descriptor.
    pub const RX_MPDU: Id = (0x0, 0xc1);
    /// `TX_CMD` answer: the result of one transmitted frame.
    pub const TX_RESP: Id = (0x0, 0x1c);
    /// `SCAN_COMPLETE_UMAC`.
    pub const SCAN_COMPLETE: Id = (0x0, 0x0f);
    /// `SESSION_PROTECTION_NOTIF`.
    pub const SESSION_PROTECTION: Id = (0x3, 0xfb);
    /// `MISSED_BEACONS_NOTIF` (link lost).
    pub const MISSED_BEACONS: Id = (0x3, 0xf6);
    /// `BA_NOTIF`: block acknowledgement of frames the firmware sent aggregated.
    pub const BA_NOTIF: Id = (0x0, 0xc5);
    /// `FRAME_RELEASE`: the reorder timer of a receive session ran out.
    pub const FRAME_RELEASE: Id = (0x0, 0xc3);
    /// `BAR_FRAME_RELEASE`: the access point moved a receive window (block ack request).
    pub const BAR_FRAME_RELEASE: Id = (0x0, 0xc2);
}

/// Context actions (`FW_CTXT_ACTION_*`).
pub const ADD: u32 = 1;
/// Modify an existing context.
pub const MODIFY: u32 = 2;
/// Remove a context.
pub const REMOVE: u32 = 3;

/// `FW_MAC_TYPE_BSS_STA`.
pub const MAC_TYPE_BSS_STA: u32 = 5;
/// `MAC_CFG_FILTER_ACCEPT_GRP`.
pub const FILTER_ACCEPT_GRP: u32 = 1 << 2;
/// `MAC_CFG_FILTER_ACCEPT_BEACON`.
pub const FILTER_ACCEPT_BEACON: u32 = 1 << 3;

/// Link context modify mask bits (`LINK_CONTEXT_MODIFY_*`).
pub mod link_modify {
    /// `active`
    pub const ACTIVE: u32 = 1 << 0;
    /// basic rates
    pub const RATES: u32 = 1 << 1;
    /// protection flags
    pub const PROTECT: u32 = 1 << 2;
    /// EDCA parameters
    pub const QOS: u32 = 1 << 3;
    /// beacon interval, DTIM
    pub const BEACON_TIMING: u32 = 1 << 4;
    /// BSS colour (disabled without HE)
    pub const BSS_COLOR_DISABLE: u32 = 1 << 6;
}

/// `LINK_FLG_BSS_COLOR_DIS`.
pub const LINK_FLAG_BSS_COLOR_DIS: u32 = 1;

/// Firmware link id of the one station link.
pub const LINK_ID: u32 = 0;
/// Firmware MAC id of the station interface.
pub const MAC_ID: u32 = 1;
/// Firmware PHY context id.
pub const PHY_ID: u32 = 0;
/// Firmware station id of the access point.
pub const AP_STA_ID: u32 = 0;
/// TID of the management queue (`IWL_MGMT_TID`).
pub const MGMT_TID: u8 = 15;

/// Key flags (`IWL_SEC_KEY_FLAG_*`).
pub mod key_flag {
    /// CCMP cipher
    pub const CCMP: u32 = 0x02;
    /// TKIP cipher (here only ever the group key of a WPA/WPA2 mixed network)
    pub const TKIP: u32 = 0x03;
    /// receive only
    pub const NO_TX: u32 = 0x08;
    /// used for protected management frames
    pub const MFP: u32 = 0x20;
    /// group key
    pub const MCAST: u32 = 0x40;
}

/// What a key is for (decides its flags in `SEC_KEY_CMD`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyKind {
    /// Pairwise CCMP key; `mfp`: also protects management frames.
    Pairwise {
        /// management frame protection negotiated
        mfp: bool,
    },
    /// Group CCMP key (receive only).
    Group,
    /// Group TKIP key of a WPA/WPA2 mixed network (receive only): the firmware decrypts what the
    /// access point broadcasts and checks the Michael MIC.
    GroupTkip,
    /// Integrity group key for protected broadcast management frames (BIP-CMAC-128, ids 4 and 5).
    Igtk,
}

impl KeyKind {
    fn flags(self) -> u32 {
        match self {
            KeyKind::Pairwise { mfp: false } => key_flag::CCMP,
            KeyKind::Pairwise { mfp: true } => key_flag::CCMP | key_flag::MFP,
            KeyKind::Group => key_flag::CCMP | key_flag::NO_TX | key_flag::MCAST,
            KeyKind::GroupTkip => key_flag::TKIP | key_flag::NO_TX | key_flag::MCAST,
            KeyKind::Igtk => key_flag::CCMP | key_flag::NO_TX | key_flag::MCAST | key_flag::MFP,
        }
    }
}

/// `TX_ANT_CONFIGURATION_CMD`: the valid transmit chains.
pub fn tx_ant_config(chains: u32) -> Vec<u8> {
    chains.to_le_bytes().to_vec()
}

/// `BT_CONFIG`: coexistence with the Bluetooth part of the same card (mode `BT_COEX_NW`, modules
/// as the Linux driver sets them).
pub fn bt_config() -> Vec<u8> {
    let mut b = vec![0u8; 8];
    put32(&mut b, 0, 1);
    put32(&mut b, 4, 0x11);
    b
}

/// `SOC_CONFIGURATION_CMD`: discrete card with low latency, wake-up latency 12 ms (the values the
/// firmware file announces for this card).
pub fn soc_config() -> Vec<u8> {
    let mut b = vec![0u8; 8];
    put32(&mut b, 0, 3);
    put32(&mut b, 4, 12_000);
    b
}

/// `SCAN_CFG_CMD`: chains for scanning.
pub fn scan_config(tx_chains: u32, rx_chains: u32) -> Vec<u8> {
    let mut b = vec![0u8; 12];
    put32(&mut b, 4, tx_chains);
    put32(&mut b, 8, rx_chains);
    b
}

/// `POWER_TABLE_CMD`: device power saving allowed.
pub fn device_power() -> Vec<u8> {
    1u32.to_le_bytes().to_vec()
}

/// `MCC_UPDATE_CMD` with a two-letter country code (`b"ZZ"`: world rules).
pub fn mcc_update(cc: [u8; 2]) -> Vec<u8> {
    let mut b = vec![0u8; 28];
    put16(&mut b, 0, u16::from_be_bytes(cc));
    b[2] = 0x10; // source: driver (as Linux at start-up)
    b
}

/// Association state for [`mac_config`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MacAssoc {
    /// Association id the access point gave.
    pub aid: u16,
}

/// `MAC_CONFIG_CMD` for the station interface.
pub fn mac_config(action: u32, addr: Mac, filter: u32, assoc: Option<MacAssoc>) -> Vec<u8> {
    let mut b = vec![0u8; 56];
    put32(&mut b, 0, MAC_ID);
    put32(&mut b, 4, action);
    put32(&mut b, 8, MAC_TYPE_BSS_STA);
    b[12..18].copy_from_slice(&addr);
    put32(&mut b, 20, filter);
    // wifi_gen (24..32): no HE/EHT in the first stage
    put32(&mut b, 32, 1); // nic_not_ack_enabled
    if let Some(a) = assoc {
        b[36] = 1; // client.is_assoc
        put16(&mut b, 40, a.aid);
    }
    b
}

/// EDCA parameters of one access category.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ac {
    /// CWmin
    pub cw_min: u16,
    /// CWmax
    pub cw_max: u16,
    /// AIFSN
    pub aifsn: u8,
    /// TXOP limit in microseconds
    pub txop_us: u16,
}

impl Ac {
    /// The default before the access point's parameters are known.
    pub const DEFAULT: Ac = Ac { cw_min: 15, cw_max: 1023, aifsn: 2, txop_us: 0 };
}

/// Link settings for [`link_config`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Link {
    /// Own address on the link.
    pub addr: Mac,
    /// PHY context of the link (`0xff`: none yet).
    pub phy_id: u32,
    /// Fields changed (`link_modify::*`), 0 for add.
    pub modify: u32,
    /// Link active (transmitting).
    pub active: bool,
    /// Basic CCK rates (bits 0-3: 1, 2, 5.5, 11 Mbit/s).
    pub cck_rates: u32,
    /// Basic OFDM rates (bits 0-7: 6 ... 54 Mbit/s).
    pub ofdm_rates: u32,
    /// Short slot time.
    pub short_slot: bool,
    /// `protection_flags` (bit 0: 802.11g, bit 1: HT, bit 2: 40 MHz).
    pub protection: u32,
    /// `qos_flags` (bit 0 update EDCA, bit 1 TGn/QoS).
    pub qos_flags: u32,
    /// EDCA per access category in the firmware's order: background, best effort, video, voice.
    pub ac: [Ac; 4],
    /// Beacon interval (TU).
    pub beacon_interval: u32,
    /// DTIM interval (TU).
    pub dtim_interval: u32,
    /// `flags` (`LINK_FLG_*`).
    pub flags: u32,
}

impl Link {
    /// A link that exists but has no channel yet.
    pub fn new(addr: Mac) -> Link {
        Link {
            addr,
            phy_id: 0xff,
            modify: 0,
            active: false,
            cck_rates: 0,
            ofdm_rates: 0,
            short_slot: false,
            protection: 0,
            qos_flags: 0,
            ac: [Ac { cw_min: 0, cw_max: 0, aifsn: 0, txop_us: 0 }; 4],
            beacon_interval: 0,
            dtim_interval: 0,
            flags: 0,
        }
    }
}

/// `LINK_CONFIG_CMD`.
pub fn link_config(action: u32, l: &Link) -> Vec<u8> {
    let mut b = vec![0u8; 208];
    put32(&mut b, 0, action);
    put32(&mut b, 4, LINK_ID);
    put32(&mut b, 8, MAC_ID);
    put32(&mut b, 12, l.phy_id);
    b[16..22].copy_from_slice(&l.addr);
    put32(&mut b, 24, l.modify);
    put32(&mut b, 28, l.active as u32);
    put32(&mut b, 36, l.cck_rates);
    put32(&mut b, 40, l.ofdm_rates);
    put32(&mut b, 48, l.short_slot as u32);
    put32(&mut b, 52, l.protection);
    put32(&mut b, 56, l.qos_flags);
    for (i, ac) in l.ac.iter().enumerate() {
        let o = 60 + i * 8;
        put16(&mut b, o, ac.cw_min);
        put16(&mut b, o + 2, ac.cw_max);
        b[o + 4] = ac.aifsn;
        if action != ADD {
            b[o + 5] = 1 << i; // fifos_mask (as the Linux driver still fills it on modify)
        }
        put16(&mut b, o + 6, ac.txop_us);
    }
    put32(&mut b, 136, l.beacon_interval);
    put32(&mut b, 140, l.dtim_interval);
    put32(&mut b, 148, l.flags);
    b
}

/// `LINK_CONFIG_CMD` (remove): only the link id counts (as the Linux driver sends it).
pub fn link_remove() -> Vec<u8> {
    let mut b = vec![0u8; 208];
    put32(&mut b, 0, REMOVE);
    put32(&mut b, 4, LINK_ID);
    put32(&mut b, 12, 0xff);
    b
}

/// `PHY_CONTEXT_CMD`: primary `channel`, `width` (0: 20 MHz, 1: 40, 2: 80) and the position of
/// the primary channel in it (removal names the values it was added with).
pub fn phy_context(action: u32, channel: u8, band: Band, width: u8, ctrl_pos: u8) -> Vec<u8> {
    let mut b = vec![0u8; 32];
    put32(&mut b, 0, PHY_ID);
    put32(&mut b, 4, action);
    put32(&mut b, 8, channel as u32);
    b[12] = band.fw();
    b[13] = width;
    b[14] = ctrl_pos;
    b[28] = ctrl_pos ^ 4; // secondary control position: the other side (ctrl_pos ^ ABOVE)
    b
}

/// `STA_CONFIG_CMD` for the access point (station type peer). `mfp`: management frames are
/// protected - set until the port is open (as Linux) and after it when protection was negotiated.
/// `ht`: what an HT access point receives (two streams, RTS before them, A-MPDU parameters).
pub fn sta_config(peer: Mac, mfp: bool, ht: Option<&crate::ht::HtPeer>) -> Vec<u8> {
    let mut b = vec![0u8; 112];
    put32(&mut b, 0, AP_STA_ID);
    put32(&mut b, 4, 1 << LINK_ID);
    b[8..14].copy_from_slice(&peer);
    b[16..22].copy_from_slice(&peer);
    // station_type 0 = peer; assoc_id stays 0 for the access point
    put32(&mut b, 36, mfp as u32);
    if let Some(h) = ht {
        put32(&mut b, 40, h.mimo() as u32);
        put32(&mut b, 44, h.mimo_protection() as u32);
        put32(&mut b, 56, ((h.ampdu >> 2) & 7) as u32); // tx_ampdu_spacing
        put32(&mut b, 60, (h.ampdu & 3) as u32); // tx_ampdu_max_size
    }
    b
}

/// `STA_REMOVE_CMD`.
pub fn sta_remove() -> Vec<u8> {
    AP_STA_ID.to_le_bytes().to_vec()
}

/// `TLC_MNG_CONFIG_CMD` for a legacy (non-HT) peer: the firmware picks among `rates`
/// (bits 0-3 CCK, 4-11 OFDM).
pub fn tlc_config_legacy(rates: u16) -> Vec<u8> {
    let mut b = vec![0u8; 44];
    put32(&mut b, 0, 1 << AP_STA_ID);
    put32(&mut b, 4, PHY_ID);
    b[8] = 0; // 20 MHz
    b[9] = 0; // mode non-HT
    b[10] = 3; // chains A+B
    put16(&mut b, 14, rates);
    b
}

/// Legacy rate bitmap of a band for [`tlc_config_legacy`].
pub fn legacy_rates(band: Band) -> u16 {
    match band {
        Band::B24 => 0x0fff,
        Band::B5 => 0x0ff0,
    }
}

/// `SESSION_PROTECTION_CMD`: keep the radio on the link's channel for `duration_tu` (association).
pub fn session_protection(action: u32, duration_tu: u32) -> Vec<u8> {
    let mut b = vec![0u8; 24];
    put32(&mut b, 0, LINK_ID);
    put32(&mut b, 4, action);
    // conf_id 0: SESSION_PROTECT_CONF_ASSOC
    if action == ADD {
        put32(&mut b, 12, duration_tu);
    }
    b
}

/// `SCD_QUEUE_CONFIG_CMD` (add): a transmit queue for `tid` of the station mask with `slots` TFDs
/// (a power of two from 16) at `tfdq`, byte counts at `bc`.
pub fn scd_queue_add(sta_mask: u32, tid: u8, slots: u32, bc: u64, tfdq: u64) -> Vec<u8> {
    let mut b = vec![0u8; 36];
    put32(&mut b, 4, sta_mask);
    b[8] = tid;
    put32(&mut b, 16, slots.trailing_zeros().saturating_sub(3)); // TFD_QUEUE_CB_SIZE
    put64(&mut b, 20, bc);
    put64(&mut b, 28, tfdq);
    b
}

/// `SCD_QUEUE_CONFIG_CMD` (remove).
pub fn scd_queue_remove(sta_mask: u32, tid: u8) -> Vec<u8> {
    let mut b = vec![0u8; 36];
    put32(&mut b, 0, 1);
    put32(&mut b, 4, sta_mask);
    put32(&mut b, 8, tid as u32);
    b
}

/// `SEC_KEY_CMD` (add) for a 128-bit key of `kind` (pairwise: key id 0).
pub fn sec_key_add(key_id: u32, kind: KeyKind, key: &[u8; 16], rx_seq: u64) -> Vec<u8> {
    let mut b = vec![0u8; 80];
    put32(&mut b, 0, ADD);
    put32(&mut b, 4, 1 << AP_STA_ID);
    put32(&mut b, 8, key_id);
    put32(&mut b, 12, kind.flags());
    b[16..32].copy_from_slice(key);
    put64(&mut b, 64, rx_seq);
    b
}

/// `SEC_KEY_CMD` (add) for the TKIP group key of a WPA/WPA2 mixed network. `key` is the key as
/// nl80211 orders it (temporal key 16, Michael transmit key 8, Michael receive key 8); as in
/// the Linux driver the whole key goes into the key field and the two Michael keys again into
/// their own fields (`tkip_mic_rx_key` at 48, `tkip_mic_tx_key` at 56).
pub fn sec_key_add_tkip_group(key_id: u32, key: &[u8; 32], rx_seq: u64) -> Vec<u8> {
    let mut b = vec![0u8; 80];
    put32(&mut b, 0, ADD);
    put32(&mut b, 4, 1 << AP_STA_ID);
    put32(&mut b, 8, key_id);
    put32(&mut b, 12, KeyKind::GroupTkip.flags());
    b[16..48].copy_from_slice(key);
    b[48..56].copy_from_slice(&key[24..]);
    b[56..64].copy_from_slice(&key[16..24]);
    put64(&mut b, 64, rx_seq);
    b
}

/// `SEC_KEY_CMD` (remove) for a key added with [`sec_key_add`] or [`sec_key_add_tkip_group`].
pub fn sec_key_remove(key_id: u32, kind: KeyKind) -> Vec<u8> {
    let mut b = vec![0u8; 80];
    put32(&mut b, 0, REMOVE);
    put32(&mut b, 4, 1 << AP_STA_ID);
    put32(&mut b, 8, key_id);
    put32(&mut b, 12, kind.flags());
    b
}

/// `RX_BAID_ALLOCATION_CONFIG_CMD` v3, add: a receive session of the access point's station for
/// `tid`, starting at `ssn` with `win` frames; the answer is the BAID (4 bytes).
pub fn baid_add(tid: u8, ssn: u16, win: u16) -> Vec<u8> {
    let mut b = vec![0u8; 16];
    // action 0 = add; sta_id_mask, tid, 3 reserved, ssn, win_size
    put32(&mut b, 4, 1 << AP_STA_ID);
    b[8] = tid;
    put16(&mut b, 12, ssn & 0xfff);
    put16(&mut b, 14, win);
    b
}

/// `RX_BAID_ALLOCATION_CONFIG_CMD` v3, remove (by station and `tid`).
pub fn baid_remove(tid: u8) -> Vec<u8> {
    let mut b = vec![0u8; 16];
    put32(&mut b, 0, 2);
    put32(&mut b, 4, 1 << AP_STA_ID);
    put32(&mut b, 8, tid as u32);
    b
}

/// `TXPATH_FLUSH` for every TID of the access point's station.
pub fn tx_flush() -> Vec<u8> {
    let mut b = vec![0u8; 8];
    put32(&mut b, 0, AP_STA_ID);
    put16(&mut b, 4, 0xffff);
    b
}

/// `MCAST_FILTER_CMD`: pass every multicast frame of the access point `bssid`.
pub fn mcast_pass_all(bssid: Mac) -> Vec<u8> {
    let mut b = vec![0u8; 12];
    b[3] = 1; // pass_all
    b[4..10].copy_from_slice(&bssid);
    b
}

/// One channel of a scan.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScanChannel {
    /// Channel number.
    pub channel: u8,
    /// Send probe requests (wildcard SSID); `false`: only listen.
    pub active: bool,
}

/// Size of `SCAN_REQ_UMAC` v18.
pub const SCAN_REQ_LEN: usize = 1948;
const SCAN_MAX_CHANNELS: usize = 68;

/// `SCAN_REQ_UMAC` v18: one pass over `channels`, probe requests from `addr` with the wildcard SSID.
pub fn scan_request(uid: u32, addr: Mac, channels: &[ScanChannel], associated: bool) -> Vec<u8> {
    let mut b = vec![0u8; SCAN_REQ_LEN];
    put32(&mut b, 0, uid);
    put32(&mut b, 4, 6); // ooc priority (as Linux for a normal scan)
    // general parameters (8..44)
    put16(&mut b, 8, (1 << 1) | (1 << 7)); // PASS_ALL | ADAPTIVE_DWELL
    b[12] = 10; // active dwell, both LMACs
    b[13] = 10;
    b[14] = 2; // adaptive dwell: 2.4 GHz
    b[15] = 8; // 5 GHz
    b[16] = 10; // social channels
    put16(&mut b, 18, 300); // adaptive dwell budget
    if associated {
        // with a connection (as Linux, scan type "mild"): at most 120 ms away from its channel,
        // then 120 ms back on it - beacons and frames of the access point keep coming in
        put32(&mut b, 20, 120); // max_out_of_time
        put32(&mut b, 28, 120); // suspend_time
    }
    put32(&mut b, 36, 6); // scan priority
    b[40] = 110; // passive dwell
    b[41] = 110;
    // channel parameters (44..592)
    let n = channels.len().min(SCAN_MAX_CHANNELS);
    b[44] = 0x27; // EBS | EBS_ACCURATE | CACHE_ADD | ENABLE_CHAN_ORDER
    b[45] = n as u8;
    b[46] = 10;
    b[47] = 2;
    for (i, c) in channels.iter().take(n).enumerate() {
        let o = 48 + i * 8;
        let band = Band::of_channel(c.channel);
        put32(&mut b, o, (c.active as u32) | ((band.fw() as u32) << 30));
        b[o + 4] = c.channel;
        b[o + 6] = 1; // iter_count
    }
    // periodic parameters (592..604): one iteration
    b[594] = 1;
    // probe request template (604..1140)
    let (hdr, b24, b5) = probe_template(addr);
    let mut buf = Vec::new();
    let mut seg = |o: usize, part: &[u8], buf: &mut Vec<u8>| {
        put16(&mut b, o, buf.len() as u16);
        put16(&mut b, o + 2, part.len() as u16);
        buf.extend_from_slice(part);
    };
    seg(604, &hdr, &mut buf);
    seg(608, &b24, &mut buf);
    seg(612, &b5, &mut buf);
    seg(616, &[], &mut buf); // 6 GHz
    seg(620, &[], &mut buf); // common
    b[624..624 + buf.len()].copy_from_slice(&buf);
    b
}

/// Probe request: header with the wildcard SSID element, then the per-band rate elements.
fn probe_template(addr: Mac) -> (Vec<u8>, Vec<u8>, Vec<u8>) {
    let mut hdr = vec![0x40, 0, 0, 0];
    hdr.extend_from_slice(&[0xff; 6]);
    hdr.extend_from_slice(&addr);
    hdr.extend_from_slice(&[0xff; 6]);
    hdr.extend_from_slice(&[0, 0, 0, 0]); // sequence, SSID element (empty)
    let mut b24 = vec![3, 1, 0]; // DS parameter set (the firmware puts the channel)
    b24.extend_from_slice(&crate::frame::RATES_24);
    b24.extend_from_slice(&crate::frame::EXT_RATES_24);
    (hdr, b24, crate::frame::RATES_5.to_vec())
}
