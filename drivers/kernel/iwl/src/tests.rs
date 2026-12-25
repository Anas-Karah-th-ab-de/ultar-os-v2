//! The builders and parsers against bytes the Linux driver exchanged with the same card and
//! firmware (`trace_data.rs`; key material replaced by a pattern).

use crate::ba;
use crate::cmd::{self, Ac, KeyKind, Link, ScanChannel};
use crate::frame::{self, Mgmt};
use crate::ht::{self, HtPeer};
use crate::vht::{self, Trust, VhtPeer};
use crate::rx;
use crate::Band;

#[path = "trace_data.rs"]
pub(crate) mod trace;

pub(crate) fn hex(s: &str) -> Vec<u8> {
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
}

const OWN: [u8; 6] = [0x20, 0xbd, 0x1d, 0xc7, 0xf1, 0x87];
const AP: [u8; 6] = [0x32, 0xec, 0x58, 0xec, 0x6e, 0x54];

#[test]
fn fixed_configuration_commands_match_linux() {
    assert_eq!(cmd::bt_config(), hex(trace::BT));
    assert_eq!(cmd::soc_config(), hex(trace::SOC));
    assert_eq!(cmd::scan_config(3, 3), hex(trace::SCANCFG));
    assert_eq!(crate::regulatory::ask(crate::regulatory::WHATEVER, crate::regulatory::ASK), hex(trace::MCC));
}

#[test]
fn mac_and_link_add_match_linux() {
    assert_eq!(cmd::mac_config(cmd::ADD, OWN, cmd::FILTER_ACCEPT_GRP | cmd::FILTER_ACCEPT_BEACON, None), hex(trace::MAC_ADD));
    assert_eq!(cmd::link_config(cmd::ADD, &Link::new(OWN)), hex(trace::LINK_ADD));
}

#[test]
fn phy_and_session_protection_match_linux() {
    assert_eq!(cmd::phy_context(cmd::ADD, 149, Band::B5, 0, 0), hex(trace::PHY_ADD));
    // Linux widened the same context to 80 MHz (channel 149 lowest of 149-161)
    assert_eq!(cmd::phy_context(cmd::MODIFY, 149, Band::B5, 2, 1), hex(trace::PHY_80));
    assert_eq!(cmd::session_protection(cmd::ADD, 878), hex(trace::SESSION_ADD));
    assert_eq!(cmd::session_protection(cmd::REMOVE, 0), hex(trace::SESSION_REMOVE));
}

/// Linux gave the access point firmware station 9; ours is station 0. Everything else must agree.
fn with_sta_mask(mut b: Vec<u8>, at: usize, mask: u32) -> Vec<u8> {
    b[at..at + 4].copy_from_slice(&mask.to_le_bytes());
    b
}

#[test]
fn station_rate_control_queue_and_keys_match_linux() {
    let mut sta = hex(trace::STA_ADD);
    sta[0..4].copy_from_slice(&0u32.to_le_bytes());
    assert_eq!(cmd::sta_config(AP, true, None), sta);
    assert_eq!(cmd::tlc_config_legacy(cmd::legacy_rates(Band::B5)), with_sta_mask(hex(trace::TLC_PRE), 0, 1));
    assert_eq!(cmd::scd_queue_add(0x200, 15, 128, 0xfcd2_4000, 0xffcb_8000), hex(trace::SCD_ADD));
    let key: [u8; 16] = core::array::from_fn(|i| 0x10 + i as u8);
    assert_eq!(cmd::sec_key_add(0, KeyKind::Pairwise { mfp: false }, &key, 0), with_sta_mask(hex(trace::KEY_PTK), 4, 1));
    assert_eq!(cmd::sec_key_add(1, KeyKind::Group, &key, 0), with_sta_mask(hex(trace::KEY_GTK), 4, 1));
}

#[test]
fn scan_request_has_the_linux_layout() {
    let linux = hex(trace::SCAN);
    let ours = cmd::scan_request(0, OWN, &[ScanChannel { channel: 149, active: true }], false);
    // with a connection only the times away from and back on its channel differ
    let connected = cmd::scan_request(0, OWN, &[ScanChannel { channel: 149, active: true }], true);
    assert_eq!((connected[20], connected[28]), (120, 120));
    assert_eq!((&connected[..20], &connected[36..]), (&ours[..20], &ours[36..]));
    assert_eq!(ours.len(), linux.len());
    // general, channel and periodic parameters agree byte for byte
    assert_eq!(ours[..604], linux[..604]);
    // the probe request header (26 bytes: header + wildcard SSID) agrees
    assert_eq!(ours[624..650], linux[624..650]);
    assert_eq!(&ours[604..608], &linux[604..608]);
}

#[test]
fn probe_response_from_the_trace() {
    let buf = hex(trace::PROBE_RESP);
    let p = rx::packet(&buf).unwrap();
    assert!(p.is(cmd::notif::RX_MPDU));
    let m = rx::mpdu(p.payload).unwrap();
    assert!(m.ok);
    assert_eq!(m.channel, 149);
    assert_eq!(m.signal_dbm, -58);
    let bss = frame::parse_bss(&m.to_vec(), m.channel, m.signal_dbm).unwrap();
    assert_eq!(bss.bssid, AP);
    assert_eq!(bss.ssid(), b"Ak");
    assert_eq!(bss.beacon_interval, 100);
    assert!(bss.rsn().is_some());
    assert_eq!(bss.basic_rates(), (0, 0x15));
    assert!(frame::wmm_parameters(&bss.ies).is_some());
}

#[test]
fn authentication_and_association_answers_from_the_trace() {
    let buf = hex(trace::AUTH_RESP);
    let m = rx::mpdu(rx::packet(&buf).unwrap().payload).unwrap();
    assert_eq!(frame::parse_mgmt(&m.to_vec()), Some(Mgmt::Auth { from: AP, algorithm: 0, transaction: 2, status: 0 }));
    let buf = hex(trace::ASSOC_RESP);
    let m = rx::mpdu(rx::packet(&buf).unwrap().payload).unwrap();
    match frame::parse_mgmt(&m.to_vec()) {
        Some(Mgmt::AssocResp { from, status, aid, ies }) => {
            assert_eq!((from, status, aid), (AP, 0, 2));
            let edca = frame::wmm_edca(frame::wmm_parameters(&ies).unwrap()).unwrap();
            // as Linux configured the link after association: BK, BE, VI, VO
            assert_eq!(edca[0], Ac { cw_min: 15, cw_max: 1023, aifsn: 7, txop_us: 0 });
            assert_eq!(edca[1], Ac { cw_min: 15, cw_max: 1023, aifsn: 3, txop_us: 0 });
            assert_eq!(edca[2], Ac { cw_min: 7, cw_max: 15, aifsn: 2, txop_us: 3008 });
            assert_eq!(edca[3], Ac { cw_min: 3, cw_max: 7, aifsn: 2, txop_us: 1504 });
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn eapol_data_frame_becomes_ethernet() {
    // the trace hides data payloads: put the LLC/SNAP header and EAPOL version back
    let mut buf = hex(trace::EAPOL_RX);
    let body = 8 + rx::MPDU_DESC_LEN + 26 + 2;
    buf[body..body + 9].copy_from_slice(&[0xaa, 0xaa, 3, 0, 0, 0, 0x88, 0x8e, 2]);
    let m = rx::mpdu(rx::packet(&buf).unwrap().payload).unwrap();
    assert_eq!(m.header.len(), 26);
    assert_eq!(frame::ethertype(m.body), Some(0x888e));
    let eth = frame::from_80211(m.header, m.body, m.amsdu).unwrap();
    assert_eq!(&eth[0..6], &OWN);
    assert_eq!(&eth[6..12], &AP);
    assert_eq!(&eth[12..14], &[0x88, 0x8e]);
    assert_eq!(eth[14], 2); // EAPOL version 2
}

#[test]
fn a_frame_shorter_than_the_header_it_names_is_none() {
    let mut p = vec![0u8; rx::MPDU_DESC_LEN + 24];
    // 24 bytes of a QoS data frame, whose header has 26
    (p[0], p[rx::MPDU_DESC_LEN]) = (24, 0x88);
    assert!(rx::mpdu(&p).is_none());
    // without QoS it is a whole header with nothing behind it
    p[rx::MPDU_DESC_LEN] = 0x08;
    assert_eq!(rx::mpdu(&p).map(|m| (m.header.len(), m.body.len())), Some((24, 0)));
}

#[test]
fn transmit_result_of_the_authentication() {
    let buf = hex(trace::TX_RESP_AUTH);
    let p = rx::packet(&buf).unwrap();
    assert!(p.is(cmd::notif::TX_RESP));
    let r = rx::tx_result(p.payload).unwrap();
    assert!(r.delivered());
    assert_eq!(r.frame_ctrl, frame::FC_AUTH);
    assert_eq!(r.queue, 1);
    // the frame went out of slot 0: the firmware is done up to slot 1 (not inclusive)
    assert_eq!(r.ssn, Some(1));
    assert_eq!(ba::reclaimed(0, 1, 1, 256), Some(1));
}

#[test]
fn frames_we_send() {
    let a = frame::auth_open(AP, OWN, 0);
    assert_eq!(a.len(), 30);
    assert_eq!(&a[24..], &[0, 0, 1, 0, 0, 0]);
    let rsn = [48u8, 20, 1, 0, 0, 0x0f, 0xac, 4, 1, 0, 0, 0x0f, 0xac, 4, 1, 0, 0, 0x0f, 0xac, 2, 0, 0];
    let p = frame::AssocParams { ssid: b"Ak", channel: 149, rsn: Some(&rsn), wmm: true, short_slot: false, ht: None, vht: None };
    let f = frame::assoc_request(AP, OWN, 1, &p);
    assert_eq!(&f[24..28], &[0x11, 0, 10, 0]);
    assert_eq!(frame::element(&f[28..], 0), Some(&b"Ak"[..]));
    assert_eq!(frame::element(&f[28..], 48), Some(&rsn[2..]));
    let mut eth = vec![0xffu8; 6];
    eth.extend_from_slice(&OWN);
    eth.extend_from_slice(&[0x08, 0x06, 1, 2, 3]);
    let (h, b) = frame::to_80211(&eth, AP, true, 5).unwrap();
    assert_eq!(h.len(), 26);
    assert_eq!(&h[..2], &[0x88, 0x41]);
    assert_eq!(&h[4..10], &AP);
    assert_eq!(&h[10..16], &OWN);
    assert_eq!(&h[16..22], &[0xff; 6]);
    assert_eq!(&b[..8], &[0xaa, 0xaa, 3, 0, 0, 0, 0x08, 0x06]);
}

#[test]
fn channels_and_frequencies() {
    assert_eq!(crate::freq_mhz(149), 5745);
    assert_eq!(crate::freq_mhz(1), 2412);
    assert_eq!(crate::channel_of(5745), Some(149));
    assert_eq!(crate::channel_of(2437), Some(6));
    assert!(crate::dfs(100) && !crate::dfs(149));
}

#[test]
fn removal_commands_match_linux_disconnect() {
    // traced on disconnect (access point station 3 there, 0 here)
    let mut key0 = vec![0u8; 80];
    key0[..16].copy_from_slice(&hex("03000000080000000000000002000000"));
    assert_eq!(cmd::sec_key_remove(0, KeyKind::Pairwise { mfp: false }), with_sta_mask(key0, 4, 1));
    let mut key1 = vec![0u8; 80];
    key1[..16].copy_from_slice(&hex("0300000008000000010000004a000000"));
    assert_eq!(cmd::sec_key_remove(1, KeyKind::Group), with_sta_mask(key1, 4, 1));
    let mut q = vec![0u8; 36];
    q[..12].copy_from_slice(&hex("01000000080000000f000000"));
    assert_eq!(cmd::scd_queue_remove(8, 15), q);
    assert_eq!(cmd::tx_flush(), hex("00000000ffff0000"));
    let mut l = vec![0u8; 208];
    l[..16].copy_from_slice(&hex("030000000000000000000000ff000000"));
    assert_eq!(cmd::link_remove(), l);
}

#[test]
fn protected_management_frames_and_keys() {
    let d = frame::deauth(AP, OWN, 3, 3, true);
    assert_eq!(&d[..2], &[0xc0, 0x40]);
    assert_eq!(&d[24..], &[3, 0]);
    assert_eq!(&frame::deauth(AP, OWN, 3, 3, false)[..2], &[0xc0, 0x00]);
    assert_eq!(frame::sa_query_request(&[8, 0, 0x12, 0x34]), Some([0x12, 0x34]));
    assert_eq!(frame::sa_query_request(&[8, 1, 0x12, 0x34]), None);
    let r = frame::sa_query_response(AP, OWN, 4, [0x12, 0x34]);
    assert_eq!((&r[..2], &r[24..]), (&[0xd0, 0x40][..], &[8, 1, 0x12, 0x34][..]));
    let sae = frame::auth(AP, OWN, 1, frame::AUTH_SAE, 1, 0, &[19, 0, 7]);
    assert_eq!(&sae[24..], &[3, 0, 1, 0, 0, 0, 19, 0, 7]);
    assert_eq!(
        frame::parse_mgmt(&sae),
        Some(Mgmt::Auth { from: OWN, algorithm: 3, transaction: 1, status: 0 })
    );
    let key = [1u8; 16];
    // flags as the Linux driver sets them: pairwise with protection 0x22, IGTK 0x6a
    assert_eq!(cmd::sec_key_add(0, KeyKind::Pairwise { mfp: true }, &key, 0)[12], 0x22);
    assert_eq!(cmd::sec_key_add(4, KeyKind::Igtk, &key, 7)[12], 0x6a);
    assert_eq!(cmd::sec_key_remove(4, KeyKind::Igtk)[8..13], [4, 0, 0, 0, 0x6a]);
    assert_eq!(cmd::sta_config(AP, true, None)[36], 1);
    assert_eq!(cmd::sta_config(AP, false, None)[36], 0);
}

/// Elements of an HT access point: capabilities `cap`, two streams, HT Operation byte 1 `op1`.
fn ht_ies(cap: u16, op1: u8, protection: u8) -> Vec<u8> {
    let mut v = vec![ht::EID_HT_CAP, 26];
    v.extend_from_slice(&cap.to_le_bytes());
    v.extend_from_slice(&[0x17, 0xff, 0xff]);
    v.resize(28, 0);
    v.extend_from_slice(&[ht::EID_HT_OP, 22, 6, op1, protection]);
    v.resize(28 + 24, 0);
    v
}

#[test]
fn ht_access_point_gives_width_rates_and_station_settings() {
    assert_eq!(HtPeer::parse(&[0, 2, b'A', b'k']), None);
    // 20 MHz, short guard interval, LDPC, receives STBC, no power save
    let p = HtPeer::parse(&ht_ies(0x012d, 0, 0)).unwrap();
    assert_eq!((p.width(), p.ctrl_pos(), p.mimo(), p.max_mbit()), (ht::Width::W20, 0, true, 144));
    let t = ht::tlc_config(&p, 0x0fff);
    assert_eq!(t.len(), 44);
    assert_eq!(t[8..16], [0, 1, 3, 1, 3, 0, 0xff, 0x0f]);
    assert_eq!((t[16], t[28], t[40], t[41]), (0xff, 0xff, 0xff, 0x0e));
    let s = cmd::sta_config(AP, false, Some(&p));
    assert_eq!((s[40], s[44], s[56], s[60]), (1, 0, 5, 3));
    // 40 MHz with the secondary channel below, mixed-mode protection, dynamic power save
    let p = HtPeer::parse(&ht_ies(0x0066, 7, 3)).unwrap();
    assert_eq!((p.width(), p.ctrl_pos(), p.max_mbit()), (ht::Width::W40, 4, 300));
    assert_eq!((p.mimo_protection(), p.link_protection()), (true, 6));
    assert_eq!(ht::tlc_config(&p, 0x0ff0)[8..12], [1, 1, 3, 3]);
    // the network announces a secondary channel but stays at 20 MHz
    assert_eq!(HtPeer::parse(&ht_ies(0x0066, 3, 0)).unwrap().width(), ht::Width::W20);
    // static power save: one stream only
    let p = HtPeer::parse(&ht_ies(0x0022, 5, 0)).unwrap();
    assert_eq!((p.mimo(), p.max_mbit(), ht::tlc_config(&p, 0)[28]), (false, 135, 0));
}

#[test]
fn own_ht_capabilities_and_a_declined_block_ack() {
    let c = ht::capabilities(false);
    assert_eq!(c[..7], [45, 26, 0xad, 0x11, 0x17, 0xff, 0xff]);
    assert_eq!(ht::capabilities(true)[2..4], [0xef, 0x11]);
    let p = frame::AssocParams { ssid: b"Ak", channel: 6, rsn: None, wmm: true, short_slot: true, ht: Some(&c), vht: None };
    let f = frame::assoc_request(AP, OWN, 1, &p);
    assert_eq!(frame::element(&f[28..], 45), Some(&c[2..]));
    let req = ba::addba_request(&[3, 0, 7, 0x02, 0x10, 0, 0, 0x10, 0]).unwrap();
    let f = ba::addba_response(AP, OWN, 2, false, &req, ba::DECLINED);
    assert_eq!(f[24..], [3, 1, 7, 37, 0, 0x02, 0x10, 0, 0]);
    assert_eq!(ba::addba_request(&[8, 0, 1, 2]), None);
    // the own SA Query and its answer
    let f = frame::sa_query_ask(AP, OWN, 3, [0x12, 0x34]);
    assert_eq!((f[0], f[1] & 0x40, &f[24..]), (0xd0, 0x40, &[8, 0, 0x12, 0x34][..]));
    assert_eq!(frame::sa_query_answer(&[8, 1, 0x12, 0x34]), Some([0x12, 0x34]));
    assert_eq!(frame::sa_query_answer(&[8, 0, 0x12, 0x34]), None);
}

/// A receive packet payload as the firmware writes it for a data frame the access point sent to
/// the group address, encrypted with TKIP: descriptor (`status`), header (`qos`: with the QoS field
/// and the two padding bytes behind the TKIP header), TKIP header `iv`, LLC/SNAP and an ARP type.
fn tkip_group_mpdu(status: u32, qos: bool, iv: [u8; 8]) -> Vec<u8> {
    let mut f = vec![if qos { 0x88 } else { 0x08 }, 0x42, 0, 0];
    f.extend_from_slice(&[0xff; 6]);
    f.extend_from_slice(&AP);
    f.extend_from_slice(&[2, 0, 0, 0, 0, 0x77]);
    f.extend_from_slice(&[0x10, 0]);
    if qos {
        f.extend_from_slice(&[0, 0]);
    }
    f.extend_from_slice(&iv);
    if qos {
        f.extend_from_slice(&[0, 0]);
    }
    f.extend_from_slice(&[0xaa, 0xaa, 3, 0, 0, 0, 0x08, 0x06, 1, 2, 3, 4]);
    let mut p = vec![0u8; rx::MPDU_DESC_LEN];
    p[0..2].copy_from_slice(&(f.len() as u16).to_le_bytes());
    p[3] = if qos { 0x20 } else { 0 };
    p[12..16].copy_from_slice(&status.to_le_bytes());
    (p[40], p[42]) = (50, 6);
    p.extend(f);
    p
}

#[test]
fn a_tkip_group_frame_the_firmware_decrypted() {
    // CRC and overrun fine, checksum fine, Michael MIC fine, cipher TKIP
    const GOOD: u32 = 0x3 | 1 << 5 | 1 << 6 | 0x300;
    // TSC 0x0605_0403_0201 with key id 1: TSC1, WEP seed, TSC0, key id and extended IV, TSC2..5
    let iv = [0x02, 0x22, 0x01, 0x60, 0x03, 0x04, 0x05, 0x06];
    assert_eq!(rx::tkip_header(&iv), Some((1, 0x0605_0403_0201)));
    assert_eq!(rx::tkip_header(&[0x02, 0x22, 0x01, 0x40, 3, 4, 5, 6]), None, "no extended IV: WEP");
    assert_eq!(rx::tkip_header(&iv[..7]), None);
    for qos in [false, true] {
        let p = tkip_group_mpdu(GOOD, qos, iv);
        let m = rx::mpdu(&p).unwrap();
        assert!(m.ok && m.decrypted);
        assert_eq!(m.tkip, Some(rx::Tkip { key_id: 1, tsc: 0x0605_0403_0201, mic_ok: true }));
        assert_eq!(m.header.len(), if qos { 26 } else { 24 });
        // the body starts behind the TKIP header (and the padding)
        assert_eq!(frame::ethertype(m.body), Some(0x0806));
        let eth = frame::from_80211(m.header, m.body, m.amsdu).unwrap();
        assert_eq!((&eth[0..6], &eth[12..14], &eth[14..]), (&[0xff; 6][..], &[0x08, 0x06][..], &[1, 2, 3, 4][..]));
    }
    // a wrong Michael MIC: decrypted, not fine, and said so
    let m = rx::mpdu(&tkip_group_mpdu(GOOD & !(1 << 6), false, iv)).map(|m| (m.ok, m.decrypted, m.tkip.map(|t| t.mic_ok)));
    assert_eq!(m, Some((false, true, Some(false))));
    // a wrong checksum (no key, another key): not decrypted at all
    let m = rx::mpdu(&tkip_group_mpdu(GOOD & !(1 << 5), false, iv)).map(|m| (m.decrypted, m.tkip));
    assert_eq!(m, Some((false, None)));
    // a CCMP frame carries no TKIP header
    let m = rx::mpdu(&tkip_group_mpdu(0x3 | 1 << 6 | 0x200 | 1 << 11, false, iv)).map(|m| (m.ok, m.decrypted, m.tkip));
    assert_eq!(m, Some((true, true, None)));
}

#[test]
fn a_ccmp_frame_gives_its_packet_number_and_subframe_index() {
    // CRC and overrun fine, MIC fine, cipher CCM, decrypted
    const CCMP: u32 = 0x3 | 1 << 6 | 0x200 | 1 << 11;
    // PN 0x0605_0403_0201 with key id 0: PN0, PN1, reserved, key id and extended IV, PN2..PN5
    let hdr = [0x01, 0x02, 0x00, 0x20, 0x03, 0x04, 0x05, 0x06];
    for qos in [false, true] {
        let mut p = tkip_group_mpdu(CCMP, qos, hdr);
        p[4] = 0x80 | 2; // the third and last subframe of a split A-MSDU
        let m = rx::mpdu(&p).unwrap();
        assert_eq!((m.ccmp, m.subframe, m.last_subframe), (Some((0, 0x0605_0403_0201)), 2, true));
        assert_eq!(frame::ethertype(m.body), Some(0x0806), "the body starts behind the CCMP header");
    }
    // a TKIP frame, or one the firmware did not decrypt, gives none
    assert_eq!(rx::mpdu(&tkip_group_mpdu(0x3 | 1 << 5 | 1 << 6 | 0x300, false, hdr)).unwrap().ccmp, None);
    assert_eq!(rx::mpdu(&tkip_group_mpdu(0x3 | 0x200, false, hdr)).unwrap().ccmp, None);
}

#[test]
fn replayed_sequence_counters_are_refused() {
    let mut r = rx::Replay::after(5);
    assert!(!r.admit(5) && !r.admit(4) && !r.admit(0));
    assert!(r.fresh(6) && r.fresh(6), "looking does not move the counter");
    assert!(r.admit(6) && !r.admit(6) && !r.fresh(6));
    assert!(r.admit(1 << 40) && !r.admit(7));
    // only 48 bits of the handshake's counter count
    assert!(rx::Replay::after(0xffff_0000_0000_0001).admit(2));
}

#[test]
fn the_tkip_group_key_command_has_the_linux_layout() {
    // nl80211 order: temporal key, Michael transmit key, Michael receive key
    let key: [u8; 32] = core::array::from_fn(|i| i as u8);
    let b = cmd::sec_key_add_tkip_group(2, &key, 0x0102);
    assert_eq!(b.len(), 80);
    assert_eq!(b[0..16], [1, 0, 0, 0, 1, 0, 0, 0, 2, 0, 0, 0, 0x4b, 0, 0, 0]); // add, station 0, key 2, TKIP | no tx | multicast
    assert_eq!(b[16..48], key);
    assert_eq!(b[48..56], key[24..], "tkip_mic_rx_key");
    assert_eq!(b[56..64], key[16..24], "tkip_mic_tx_key");
    assert_eq!(b[64..80], [2, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    let r = cmd::sec_key_remove(2, KeyKind::GroupTkip);
    assert_eq!((r[0], r[8], r[12]), (3, 2, 0x4b));
    assert!(r[16..].iter().all(|x| *x == 0), "no key material in a removal");
}

/// VHT elements: capabilities `cap` with the received MCS map `rx_map`, operation `width` with
/// the centre channel `centre`.
fn vht_ies(cap: u32, rx_map: u16, width: u8, centre: u8) -> Vec<u8> {
    let mut v = vec![vht::EID_VHT_CAP, 12];
    v.extend_from_slice(&cap.to_le_bytes());
    v.extend_from_slice(&rx_map.to_le_bytes());
    v.resize(14, 0);
    v.extend_from_slice(&[vht::EID_VHT_OP, 5, width, centre, 0, 0, 0]);
    v
}

#[test]
fn vht_access_point_gives_80_mhz_and_its_rates() {
    // channel 36 of the block 36-48 (centre 42), 40 MHz above for 802.11n, two streams MCS 0-9,
    // short guard interval at 80 MHz, LDPC, receives STBC: what a Wi-Fi 5 router sends
    let mut ies = ht_ies(0x016f, 5, 0);
    ies.extend(vht_ies(0x0000_01b0, 0xfffa, 1, 42));
    let h = HtPeer::parse(&ies).unwrap();
    let v = VhtPeer::parse(&ies, 36).unwrap();
    assert_eq!((v.width(&h), v.ctrl_pos(36), v.streams(&h), v.max_mbit(&h)), (ht::Width::W80, 1, 2, 866));
    // the primary channel anywhere in the block: 36, 40 below the centre, 44, 48 above
    let pos: Vec<u8> = [36u8, 40, 44, 48].iter().map(|c| VhtPeer::parse(&ies, *c).unwrap().ctrl_pos(*c)).collect();
    assert_eq!(pos, [1, 0, 4, 5]);
    // the same position Linux sent for channel 149 in 149-161 (the traced PHY_CONTEXT_CMD)
    let mut high = ht_ies(0x016f, 5, 0);
    high.extend(vht_ies(0x1b0, 0xfffa, 1, 155));
    let p = VhtPeer::parse(&high, 149).unwrap();
    assert_eq!(cmd::phy_context(cmd::MODIFY, 149, Band::B5, p.width(&h) as u8, p.ctrl_pos(149)), hex(trace::PHY_80));
    // rate control: 80 MHz, mode VHT, both chains, short guard interval at 20/40/80, STBC+LDPC,
    // MCS 0-9 for one and for two streams, MPDUs up to 3895 bytes
    let t = vht::tlc_config(&h, &v, 0x0ff0);
    assert_eq!(t.len(), 44);
    assert_eq!(t[8..16], [2, 2, 3, 7, 3, 0, 0xf0, 0x0f]);
    assert_eq!((&t[16..20], &t[20..28], &t[28..32], &t[32..40]), (&[0xff, 3, 0, 0][..], &[0u8; 8][..], &[0xff, 3, 0, 0][..], &[0u8; 8][..]));
    assert_eq!(u16::from_le_bytes([t[40], t[41]]), 3895);
}

#[test]
fn vht_stays_narrow_or_away_when_the_network_does() {
    // not a VHT access point; one without a single stream
    assert_eq!(VhtPeer::parse(&ht_ies(0x016f, 5, 0), 36), None);
    assert_eq!(VhtPeer::parse(&vht_ies(0x1b0, 0xffff, 1, 42), 36), None);
    // operation at 20/40 MHz: VHT rates at the 802.11n width (MCS 9 at 40 MHz: 2 x 200 Mbit/s)
    let mut ies = ht_ies(0x016f, 5, 0);
    ies.extend(vht_ies(0x1b0, 0xfffa, 0, 0));
    let (h, v) = (HtPeer::parse(&ies).unwrap(), VhtPeer::parse(&ies, 36).unwrap());
    assert_eq!((v.centre, v.width(&h), v.max_mbit(&h)), (0, ht::Width::W40, 400));
    assert_eq!(vht::tlc_config(&h, &v, 0)[8..12], [1, 2, 3, 3]);
    // 20 MHz: no MCS 9, no 40 MHz guard interval bit
    let mut ies = ht_ies(0x012d, 0, 0);
    ies.extend(vht_ies(0x1b0, 0xfffa, 0, 0));
    let (h, v) = (HtPeer::parse(&ies).unwrap(), VhtPeer::parse(&ies, 36).unwrap());
    let t = vht::tlc_config(&h, &v, 0);
    assert_eq!((v.width(&h), v.max_mbit(&h), &t[8..12], &t[16..18]), (ht::Width::W20, 173, &[0, 2, 3, 1][..], &[0xff, 1][..]));
    // a centre that does not hold the primary channel, and the old 160 MHz coding: no 80 MHz
    for (width, centre) in [(1, 58), (1, 43), (2, 50)] {
        let mut ies = ht_ies(0x016f, 5, 0);
        ies.extend(vht_ies(0x1b0, 0xfffa, width, centre));
        assert_eq!(VhtPeer::parse(&ies, 44).unwrap().centre, 0, "{width} {centre}");
    }
    // 80 MHz announced but 802.11n at 20 MHz: stays at 20 MHz
    let mut ies = ht_ies(0x012d, 0, 0);
    ies.extend(vht_ies(0x1b0, 0xfffa, 1, 42));
    assert_eq!(VhtPeer::parse(&ies, 36).unwrap().width(&HtPeer::parse(&ies).unwrap()), ht::Width::W20);
    // one stream only (map 0xfffe: MCS 0-9 with one stream), long guard interval at 80 MHz
    let mut ies = ht_ies(0x016f, 5, 0);
    ies.extend(vht_ies(0x10, 0xfffe, 1, 42));
    let (h, v) = (HtPeer::parse(&ies).unwrap(), VhtPeer::parse(&ies, 36).unwrap());
    let t = vht::tlc_config(&h, &v, 0);
    assert_eq!((v.streams(&h), v.max_mbit(&h), t[11], t[12], &t[28..32]), (1, 390, 3, 2, &[0u8; 4][..]));
}

#[test]
fn own_vht_capabilities_follow_the_ht_ones_in_the_request() {
    let (c, v) = (ht::capabilities(true), vht::capabilities());
    assert_eq!(v, [191, 12, 0xb0, 0x01, 0, 0, 0xfa, 0xff, 0, 0, 0xfa, 0xff, 0, 0]);
    let p = frame::AssocParams { ssid: b"Ak", channel: 36, rsn: None, wmm: true, short_slot: false, ht: Some(&c), vht: Some(&v) };
    let f = frame::assoc_request(AP, OWN, 1, &p);
    let ids: Vec<u8> = frame::elements(&f[28..]).map(|e| e.0).collect();
    assert_eq!(ids, [0, 1, 45, 191, 221]);
    assert_eq!(frame::element(&f[28..], 191), Some(&v[2..]));
    // without it the request is the one of before
    let q = frame::AssocParams { vht: None, ..p.clone() };
    assert_eq!(frame::element(&frame::assoc_request(AP, OWN, 1, &q)[28..], 191), None);
}

#[test]
fn a_failed_vht_attempt_falls_back_and_a_working_fallback_keeps_it_off() {
    let t = Trust::Try;
    // worked: stays; too short to tell: stays
    assert_eq!(t.after(true, false, Some(true)), Trust::Try);
    assert_eq!(t.after(true, false, None), Trust::Try);
    // failed with 802.11ac: once without
    let t = t.after(true, false, Some(false));
    assert_eq!(t, Trust::SkipOnce);
    // without it fails too (a wrong password): 802.11ac was not the reason
    assert_eq!(t.after(false, true, Some(false)), Trust::Try);
    // an access point without 802.11ac in between says nothing
    assert_eq!(t.after(false, false, Some(true)), Trust::SkipOnce);
    // without it works: off until the next start, whatever follows
    let off = t.after(false, true, Some(true));
    assert_eq!(off, Trust::Off);
    assert_eq!(off.after(true, false, Some(true)), Trust::Off);
}

#[test]
fn the_own_element_says_whether_management_frames_are_protected() {
    let psk = [48, 20, 1, 0, 0, 0x0f, 0xac, 4, 1, 0, 0, 0x0f, 0xac, 4, 1, 0, 0, 0x0f, 0xac, 2, 0, 0];
    assert!(!frame::rsn_wants_mfp(&psk));
    let mut eap = psk;
    (eap[19], eap[20]) = (5, 0xc0);
    assert!(frame::rsn_wants_mfp(&eap));
    for n in 0..eap.len() - 2 {
        assert!(!frame::rsn_wants_mfp(&eap[..n]), "cut off at {n}");
    }
    eap[8] = 200;
    assert!(!frame::rsn_wants_mfp(&eap), "a count that lies");
}
