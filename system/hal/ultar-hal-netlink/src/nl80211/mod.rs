//! nl80211, the kernel's Wi-Fi interface: station interfaces, scanning,
//! connecting with the supplicant in user space (keys installed by this
//! service, EAPOL frames over the control port of nl80211), the port opened
//! after the handshake, link signal.
//!
//! Kernels before 4.17 (the RK3128 TV box: Linux 3.10) have no control port
//! over nl80211 (`CONTROL_PORT_FRAME` is not among the family's commands):
//! there the EAPOL frames go over a link-layer socket for `ETH_P_PAE` bound to
//! the interface, opened at connect, as every supplicant did before.
//!
//! Constants are those of `linux/nl80211.h` (checked against the header).

mod parse;

pub use parse::{parse_bss, parse_event, parse_interface};

use crate::attr::{Builder, F_DUMP, F_REQUEST};
use crate::genl::{self, Family};
use crate::socket::{Socket, CHANGE, GENERIC};
use crate::NetError;
use std::time::Duration;

/// Commands.
pub mod cmd {
    /// List interfaces.
    pub const GET_INTERFACE: u8 = 5;
    /// Install a key.
    pub const NEW_KEY: u8 = 11;
    /// Station info.
    pub const GET_STATION: u8 = 17;
    /// Change a station (open the port).
    pub const SET_STATION: u8 = 18;
    /// Scan results.
    pub const GET_SCAN: u8 = 32;
    /// Start a scan.
    pub const TRIGGER_SCAN: u8 = 33;
    /// Event: scan results ready.
    pub const NEW_SCAN_RESULTS: u8 = 34;
    /// Event: scan aborted.
    pub const SCAN_ABORTED: u8 = 35;
    /// Send an authentication frame / event: one arrived.
    pub const AUTHENTICATE: u8 = 37;
    /// Associate after authenticating.
    pub const ASSOCIATE: u8 = 38;
    /// Connect / event: connect result.
    pub const CONNECT: u8 = 46;
    /// Disconnect / event: disconnected.
    pub const DISCONNECT: u8 = 48;
    /// Switch the power saving of a station on or off.
    pub const SET_POWER_SAVE: u8 = 61;
    /// EAPOL frame over the control port.
    pub const CONTROL_PORT_FRAME: u8 = 129;
}

/// Attributes.
pub mod attr {
    /// Wiphy index.
    pub const WIPHY: u16 = 1;
    /// Interface index.
    pub const IFINDEX: u16 = 3;
    /// Power saving: 0 off, 1 on (`NL80211_ATTR_PS_STATE`).
    pub const PS_STATE: u16 = 93;
    /// Interface name.
    pub const IFNAME: u16 = 4;
    /// Interface type.
    pub const IFTYPE: u16 = 5;
    /// Hardware address.
    pub const MAC: u16 = 6;
    /// Key data.
    pub const KEY_DATA: u16 = 7;
    /// Key index.
    pub const KEY_IDX: u16 = 8;
    /// Key cipher.
    pub const KEY_CIPHER: u16 = 9;
    /// Key sequence counter.
    pub const KEY_SEQ: u16 = 10;
    /// Station info (nested).
    pub const STA_INFO: u16 = 21;
    /// Frequency (MHz).
    pub const WIPHY_FREQ: u16 = 38;
    /// Information elements.
    pub const IE: u16 = 42;
    /// SSIDs to scan (nested).
    pub const SCAN_SSIDS: u16 = 45;
    /// A BSS (nested).
    pub const BSS: u16 = 47;
    /// EAPOL frame.
    pub const FRAME: u16 = 51;
    /// SSID.
    pub const SSID: u16 = 52;
    /// Authentication type.
    pub const AUTH_TYPE: u16 = 53;
    /// Reason code.
    pub const REASON_CODE: u16 = 54;
    /// Key type.
    pub const KEY_TYPE: u16 = 55;
    /// Connect timed out.
    pub const TIMED_OUT: u16 = 65;
    /// Management frame protection (1: required).
    pub const USE_MFP: u16 = 66;
    /// Station flags (mask, set).
    pub const STA_FLAGS2: u16 = 67;
    /// Control port.
    pub const CONTROL_PORT: u16 = 68;
    /// Privacy.
    pub const PRIVACY: u16 = 70;
    /// Disconnected by the access point.
    pub const DISCONNECTED_BY_AP: u16 = 71;
    /// Status code.
    pub const STATUS_CODE: u16 = 72;
    /// Pairwise ciphers.
    pub const CIPHER_SUITES_PAIRWISE: u16 = 73;
    /// Group cipher.
    pub const CIPHER_SUITE_GROUP: u16 = 74;
    /// WPA versions.
    pub const WPA_VERSIONS: u16 = 75;
    /// Key management suites.
    pub const AKM_SUITES: u16 = 76;
    /// Control port ethertype.
    pub const CONTROL_PORT_ETHERTYPE: u16 = 102;
    /// Send the control port frame unencrypted.
    pub const CONTROL_PORT_NO_ENCRYPT: u16 = 103;
    /// Fields of an authentication frame from the transaction number on (SAE).
    pub const AUTH_DATA: u16 = 156;
    /// The connection belongs to this socket (ends when it closes).
    pub const SOCKET_OWNER: u16 = 204;
    /// EAPOL over nl80211 instead of the network interface.
    pub const CONTROL_PORT_OVER_NL80211: u16 = 264;
}

/// Station interface type.
pub const IFTYPE_STATION: u32 = 2;
/// CCMP-128 cipher suite.
pub const CIPHER_CCMP: u32 = 0x000f_ac04;
/// TKIP cipher suite: only ever the group cipher of a WPA/WPA2 mixed network.
pub const CIPHER_TKIP: u32 = 0x000f_ac02;
/// PSK key management suite.
pub const AKM_PSK: u32 = 0x000f_ac02;
/// BIP-CMAC-128, the cipher of the integrity group key.
pub const CIPHER_AES_CMAC: u32 = 0x000f_ac06;
/// `NL80211_AUTHTYPE_SAE`.
pub const AUTHTYPE_SAE: u32 = 4;
/// EAPOL ethertype.
pub const ETH_P_PAE: u16 = 0x888e;
/// Station flag: authorized.
const STA_FLAG_AUTHORIZED: u32 = 1;
/// Key types.
const KEYTYPE_GROUP: u32 = 0;
const KEYTYPE_PAIRWISE: u32 = 1;

/// A Wi-Fi station interface.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WifiInterface {
    /// Interface index.
    pub index: u32,
    /// Interface name.
    pub name: String,
    /// Hardware address.
    pub mac: [u8; 6],
}

/// One network seen by a scan.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bss {
    /// Its address.
    pub bssid: [u8; 6],
    /// Frequency (MHz).
    pub freq_mhz: u32,
    /// Signal (1/100 dBm).
    pub signal_mbm: i32,
    /// Capability field (bit 4: privacy).
    pub capability: u16,
    /// Information elements (probe response, else beacon).
    pub ies: Vec<u8>,
}

/// What to connect to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConnectParams {
    /// SSID.
    pub ssid: Vec<u8>,
    /// The access point.
    pub bssid: [u8; 6],
    /// Its frequency.
    pub freq_mhz: u32,
    /// WPA2-Personal: the own RSN element (`None`: open network).
    pub rsn: Option<Vec<u8>>,
}

/// Something the kernel reports.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WifiEvent {
    /// Scan results are ready.
    ScanDone(u32),
    /// The scan was aborted.
    ScanAborted(u32),
    /// Result of a connect (status 0: associated).
    Connected {
        /// Interface.
        ifindex: u32,
        /// Access point.
        bssid: Option<[u8; 6]>,
        /// IEEE status code (0: success).
        status: u16,
    },
    /// The connection ended.
    Disconnected {
        /// Interface.
        ifindex: u32,
        /// IEEE reason code.
        reason: u16,
    },
    /// An EAPOL frame from the access point.
    Eapol {
        /// Interface.
        ifindex: u32,
        /// Sender.
        from: [u8; 6],
        /// The frame (EAPOL header first).
        frame: Vec<u8>,
    },
    /// An authentication frame of the access point while this service runs the
    /// authentication (SAE).
    AuthFrame {
        /// Interface.
        ifindex: u32,
        /// The whole 802.11 frame.
        frame: Vec<u8>,
    },
}

/// The nl80211 family on its own socket.
#[derive(Debug)]
pub struct Nl80211 {
    socket: Socket,
    family: Family,
    /// The EAPOL socket of a kernel without the control port over nl80211: its interface
    /// and descriptor (opened at connect).
    pae: Option<(u32, std::os::fd::OwnedFd)>,
}

/// The names a scan probes for: the wildcard (every network) first, then each name (at most
/// 32 octets each; longer ones are left out).
fn scan_ssids(mut b: Builder, ssids: &[Vec<u8>]) -> Builder {
    b = b.attr(1, &[]);
    let names = ssids.iter().filter(|s| !s.is_empty() && s.len() <= 32);
    for (n, ssid) in names.enumerate() {
        b = b.attr(2 + n as u16, ssid);
    }
    b
}

impl Nl80211 {
    /// Opens nl80211 and joins its `mlme` and `scan` events;
    /// [`NetError::Unavailable`] when the kernel has no Wi-Fi support.
    pub fn open() -> Result<Nl80211, NetError> {
        let mut socket = Socket::open(GENERIC)?;
        let family = genl::resolve(&mut socket, "nl80211")?;
        for group in ["mlme", "scan"] {
            if let Some(id) = family.group(group) {
                socket.join(id)?;
            }
        }
        Ok(Nl80211 {
            socket,
            family,
            pae: None,
        })
    }

    /// The descriptor (to wait for events).
    pub fn fd(&self) -> std::os::fd::BorrowedFd<'_> {
        self.socket.fd()
    }

    fn msg(&self, cmd: u8, flags: u16) -> Builder {
        genl::header(self.family.id, cmd, flags)
    }

    /// Whether EAPOL goes over nl80211's control port (kernel 4.17 and later); otherwise
    /// over the link-layer socket.
    pub fn eapol_over_nl80211(&self) -> bool {
        self.family.has_op(cmd::CONTROL_PORT_FRAME)
    }

    /// The EAPOL socket's descriptor where one is open (to wait for frames).
    pub fn pae_fd(&self) -> Option<std::os::fd::BorrowedFd<'_>> {
        use std::os::fd::AsFd;
        self.pae.as_ref().map(|(_, fd)| fd.as_fd())
    }

    /// Opens the EAPOL socket for `ifindex` on a kernel without the control port over
    /// nl80211 (before connecting, so the first handshake message is not missed).
    fn prepare_eapol(&mut self, ifindex: u32) -> Result<(), NetError> {
        if self.eapol_over_nl80211() || self.pae.as_ref().is_some_and(|(i, _)| *i == ifindex) {
            return Ok(());
        }
        self.pae = Some((ifindex, crate::sys::pae_socket(ifindex)?));
        Ok(())
    }

    /// The control-port attributes of a connect or associate request.
    fn control_port(&self, m: Builder) -> Builder {
        let m = m
            .flag(attr::CONTROL_PORT)
            .u16(attr::CONTROL_PORT_ETHERTYPE, ETH_P_PAE);
        if self.eapol_over_nl80211() {
            m.flag(attr::CONTROL_PORT_OVER_NL80211)
        } else {
            m
        }
    }

    /// The station interfaces.
    pub fn interfaces(&mut self) -> Result<Vec<WifiInterface>, NetError> {
        let answers = self
            .socket
            .request(self.msg(cmd::GET_INTERFACE, F_REQUEST | F_DUMP))?;
        Ok(answers.iter().filter_map(|a| parse_interface(a)).collect())
    }

    /// Switches the power saving of the station off (`false`) or on: off, it answers at once
    /// instead of waking for the access point's beacons (a device on mains power).
    pub fn set_power_save(&mut self, ifindex: u32, on: bool) -> Result<(), NetError> {
        let m = self
            .msg(cmd::SET_POWER_SAVE, CHANGE)
            .u32(attr::IFINDEX, ifindex)
            .u32(attr::PS_STATE, u32::from(on));
        self.socket.change(m)
    }

    /// Starts a scan of all channels for all networks.
    pub fn trigger_scan(&mut self, ifindex: u32) -> Result<(), NetError> {
        self.trigger_scan_for(ifindex, &[])
    }

    /// Starts a scan of all channels for all networks that also probes for each of `ssids`
    /// by name (directed probe requests: hidden networks answer only those).
    pub fn trigger_scan_for(&mut self, ifindex: u32, ssids: &[Vec<u8>]) -> Result<(), NetError> {
        let m = self
            .msg(cmd::TRIGGER_SCAN, CHANGE)
            .u32(attr::IFINDEX, ifindex)
            .nest(attr::SCAN_SSIDS, |b| scan_ssids(b, ssids));
        self.socket.change(m)
    }

    /// The networks of the last scan.
    pub fn scan_results(&mut self, ifindex: u32) -> Result<Vec<Bss>, NetError> {
        let m = self
            .msg(cmd::GET_SCAN, F_REQUEST | F_DUMP)
            .u32(attr::IFINDEX, ifindex);
        let answers = self.socket.request(m)?;
        Ok(answers.iter().filter_map(|a| parse_bss(a)).collect())
    }

    /// Connects (association; the handshake follows over the control port).
    pub fn connect(&mut self, ifindex: u32, p: &ConnectParams) -> Result<(), NetError> {
        let mut m = self
            .msg(cmd::CONNECT, CHANGE)
            .u32(attr::IFINDEX, ifindex)
            .attr(attr::SSID, &p.ssid)
            .attr(attr::MAC, &p.bssid)
            .u32(attr::WIPHY_FREQ, p.freq_mhz)
            .u32(attr::AUTH_TYPE, 0)
            .flag(attr::SOCKET_OWNER);
        if let Some(rsn) = &p.rsn {
            self.prepare_eapol(ifindex)?;
            m = m
                .flag(attr::PRIVACY)
                .u32(attr::WPA_VERSIONS, 2)
                .u32(attr::CIPHER_SUITES_PAIRWISE, CIPHER_CCMP)
                .u32(attr::CIPHER_SUITE_GROUP, group_cipher(rsn))
                .u32(attr::AKM_SUITES, AKM_PSK)
                .attr(attr::IE, rsn);
            m = self.control_port(m);
        }
        self.socket.change(m)
    }

    /// Sends one SAE authentication frame to `bssid`: `data` starts with the transaction
    /// number and the status (each 16 bits, little endian), then the SAE fields.
    pub fn authenticate(
        &mut self,
        ifindex: u32,
        bssid: [u8; 6],
        freq_mhz: u32,
        ssid: &[u8],
        data: &[u8],
    ) -> Result<(), NetError> {
        let m = self
            .msg(cmd::AUTHENTICATE, CHANGE)
            .u32(attr::IFINDEX, ifindex)
            .attr(attr::MAC, &bssid)
            .u32(attr::WIPHY_FREQ, freq_mhz)
            .attr(attr::SSID, ssid)
            .u32(attr::AUTH_TYPE, AUTHTYPE_SAE)
            .attr(attr::AUTH_DATA, data);
        self.socket.change(m)
    }

    /// Associates after [`Nl80211::authenticate`] succeeded, with management frame
    /// protection; `p.rsn` is the RSN element of the association request.
    pub fn associate(&mut self, ifindex: u32, p: &ConnectParams) -> Result<(), NetError> {
        let m = self
            .msg(cmd::ASSOCIATE, CHANGE)
            .u32(attr::IFINDEX, ifindex)
            .attr(attr::SSID, &p.ssid)
            .attr(attr::MAC, &p.bssid)
            .u32(attr::WIPHY_FREQ, p.freq_mhz)
            .u32(attr::USE_MFP, 1);
        self.prepare_eapol(ifindex)?;
        let mut m = self.control_port(m);
        if let Some(rsn) = &p.rsn {
            m = m.attr(attr::IE, rsn);
        }
        self.socket.change(m)
    }

    /// Disconnects (reason 3: leaving).
    pub fn disconnect(&mut self, ifindex: u32) -> Result<(), NetError> {
        if self.pae.as_ref().is_some_and(|(i, _)| *i == ifindex) {
            self.pae = None;
        }
        let m = self
            .msg(cmd::DISCONNECT, CHANGE)
            .u32(attr::IFINDEX, ifindex)
            .u16(attr::REASON_CODE, 3);
        self.socket.change(m)
    }

    /// Sends an EAPOL frame to the access point (unencrypted until the
    /// pairwise key is installed).
    pub fn send_eapol(
        &mut self,
        ifindex: u32,
        to: [u8; 6],
        frame: &[u8],
        encrypt: bool,
    ) -> Result<(), NetError> {
        if let Some((_, fd)) = self.pae.as_ref().filter(|(i, _)| *i == ifindex) {
            use std::os::fd::AsFd;
            // the link-layer socket: encrypted by the kernel once the pairwise key is in
            return Ok(crate::sys::pae_send(fd.as_fd(), ifindex, to, frame)?);
        }
        let mut m = self
            .msg(cmd::CONTROL_PORT_FRAME, CHANGE)
            .u32(attr::IFINDEX, ifindex)
            .attr(attr::FRAME, frame)
            .attr(attr::MAC, &to)
            .u16(attr::CONTROL_PORT_ETHERTYPE, ETH_P_PAE);
        if !encrypt {
            m = m.flag(attr::CONTROL_PORT_NO_ENCRYPT);
        }
        self.socket.change(m)
    }

    /// Installs a key: pairwise (`peer` given, index 0, CCMP) or group (CCMP, the 32-byte
    /// TKIP group key of a mixed network as the standard orders it, or the integrity group
    /// key at index 4 or 5).
    pub fn install_key(
        &mut self,
        ifindex: u32,
        peer: Option<[u8; 6]>,
        index: u8,
        key: &[u8],
        rsc: &[u8; 8],
    ) -> Result<(), NetError> {
        // a key this system never installs is refused here like an invalid argument (EINVAL)
        let cipher = key_cipher(peer.is_some(), index, key.len()).ok_or(NetError::Kernel(22))?;
        let mut tkip = [0u8; 32];
        let data = if cipher == CIPHER_TKIP {
            tkip = tkip_key_for_nl80211(key);
            &tkip[..]
        } else {
            key
        };
        let mut m = self
            .msg(cmd::NEW_KEY, CHANGE)
            .u32(attr::IFINDEX, ifindex)
            .attr(attr::KEY_DATA, data)
            .u8(attr::KEY_IDX, index)
            .u32(attr::KEY_CIPHER, cipher);
        tkip.fill(0);
        std::hint::black_box(&tkip);
        m = match peer {
            Some(mac) => m
                .attr(attr::MAC, &mac)
                .u32(attr::KEY_TYPE, KEYTYPE_PAIRWISE),
            None => m
                .attr(attr::KEY_SEQ, &rsc[..6])
                .u32(attr::KEY_TYPE, KEYTYPE_GROUP),
        };
        self.socket.change(m)
    }

    /// Opens the port for data after the handshake.
    pub fn authorize(&mut self, ifindex: u32, peer: [u8; 6]) -> Result<(), NetError> {
        let mut flags = [0u8; 8];
        flags[..4].copy_from_slice(&(1u32 << STA_FLAG_AUTHORIZED).to_ne_bytes());
        flags[4..].copy_from_slice(&(1u32 << STA_FLAG_AUTHORIZED).to_ne_bytes());
        let m = self
            .msg(cmd::SET_STATION, CHANGE)
            .u32(attr::IFINDEX, ifindex)
            .attr(attr::MAC, &peer)
            .attr(attr::STA_FLAGS2, &flags);
        self.socket.change(m)
    }

    /// The signal of the access point (dBm), when the driver reports it.
    pub fn signal(&mut self, ifindex: u32, peer: [u8; 6]) -> Result<Option<i8>, NetError> {
        let m = self
            .msg(cmd::GET_STATION, CHANGE)
            .u32(attr::IFINDEX, ifindex)
            .attr(attr::MAC, &peer);
        let answers = self.socket.request(m)?;
        Ok(answers.first().and_then(|a| parse::station_signal(a)))
    }

    /// The next event, waiting at most `wait`.
    pub fn next_event(&mut self, wait: Option<Duration>) -> Result<Option<WifiEvent>, NetError> {
        if let Some((ifindex, fd)) = self.pae.as_ref() {
            use std::os::fd::AsFd;
            let mut buf = [0u8; 2048];
            if let Some((n, from)) = crate::sys::pae_recv(fd.as_fd(), &mut buf)? {
                return Ok(Some(WifiEvent::Eapol {
                    ifindex: *ifindex,
                    from,
                    frame: buf[..n].to_vec(),
                }));
            }
        }
        while let Some(e) = self.socket.next_event(wait)? {
            if e.kind != self.family.id {
                continue;
            }
            if let Some(event) = parse_event(&e.payload) {
                return Ok(Some(event));
            }
        }
        Ok(None)
    }
}

/// The group cipher suite named in the RSN element `rsn` this station sends (TKIP in a
/// WPA/WPA2 mixed network, CCMP otherwise).
fn group_cipher(rsn: &[u8]) -> u32 {
    match rsn.get(4..8) {
        Some([0x00, 0x0f, 0xac, 2]) => CIPHER_TKIP,
        _ => CIPHER_CCMP,
    }
}

/// The cipher of a key by its place and length (`None`: not a key this system installs):
/// a pairwise key is CCMP and nothing else, a group key CCMP (16 bytes) or TKIP (32), the
/// key at index 4 or 5 the integrity group key.
fn key_cipher(pairwise: bool, index: u8, len: usize) -> Option<u32> {
    match (pairwise, index, len) {
        (true, 0, 16) => Some(CIPHER_CCMP),
        (false, 4 | 5, 16) => Some(CIPHER_AES_CMAC),
        (false, 0..=3, 16) => Some(CIPHER_CCMP),
        (false, 1..=3, 32) => Some(CIPHER_TKIP),
        _ => None,
    }
}

/// A TKIP group key in the order nl80211 wants (temporal key, Michael transmit key, Michael
/// receive key) from the order of the standard (12.7.1.3: temporal key, Michael key of the
/// authenticator's transmissions - what this station receives -, Michael key of the
/// supplicant's transmissions): the two Michael keys change places.
fn tkip_key_for_nl80211(key: &[u8]) -> [u8; 32] {
    let mut out = [0u8; 32];
    if key.len() == 32 {
        out[..16].copy_from_slice(&key[..16]);
        out[16..24].copy_from_slice(&key[24..]);
        out[24..].copy_from_slice(&key[16..24]);
    }
    out
}

/// Signal in 1/100 dBm as 0–100 % (−90 dBm and below 0, −30 dBm and above 100).
pub fn signal_percent(mbm: i32) -> u8 {
    let dbm = mbm / 100;
    ((dbm.clamp(-90, -30) + 90) * 100 / 60) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_scan_probes_for_the_wildcard_and_each_hidden_name() {
        let bytes = scan_ssids(
            Builder::new(0, 0),
            &[b"attic".to_vec(), vec![], vec![1; 33]],
        )
        .finish(0);
        let found: Vec<(u16, Vec<u8>)> = crate::attr::attrs(&bytes[16..])
            .map(|(k, v)| (k, v.to_vec()))
            .collect();
        assert_eq!(found, vec![(1, vec![]), (2, b"attic".to_vec())]);
    }

    #[test]
    fn signal_scale() {
        assert_eq!(signal_percent(-9000), 0);
        assert_eq!(signal_percent(-12000), 0);
        assert_eq!(signal_percent(-3000), 100);
        assert_eq!(signal_percent(-6000), 50);
    }

    #[test]
    fn key_ciphers_and_the_order_of_a_tkip_group_key() {
        assert_eq!(key_cipher(true, 0, 16), Some(CIPHER_CCMP));
        assert_eq!(key_cipher(false, 1, 16), Some(CIPHER_CCMP));
        assert_eq!(key_cipher(false, 2, 32), Some(CIPHER_TKIP));
        assert_eq!(key_cipher(false, 4, 16), Some(CIPHER_AES_CMAC));
        // never a TKIP pairwise key, no TKIP key at the integrity index, no other length
        assert_eq!(key_cipher(true, 0, 32), None);
        assert_eq!(key_cipher(false, 4, 32), None);
        assert_eq!(key_cipher(false, 1, 13), None);
        assert_eq!(key_cipher(false, 1, 5), None);
        let gtk: Vec<u8> = (0u8..32).collect();
        let k = tkip_key_for_nl80211(&gtk);
        assert_eq!(k[..16], gtk[..16]);
        assert_eq!(k[24..], gtk[16..24], "receive Michael key at offset 24");
        assert_eq!(k[16..24], gtk[24..], "transmit Michael key at offset 16");
        let ccmp = [48, 20, 1, 0, 0, 0x0f, 0xac, 4, 1, 0, 0, 0x0f, 0xac, 4];
        let mut tkip = ccmp;
        tkip[7] = 2;
        assert_eq!(group_cipher(&ccmp), CIPHER_CCMP);
        assert_eq!(group_cipher(&tkip), CIPHER_TKIP);
        assert_eq!(group_cipher(&[48, 1]), CIPHER_CCMP);
    }

    #[test]
    fn a_kernel_without_wifi_says_unavailable() {
        // This host's kernel has no cfg80211: the family is missing.
        match Nl80211::open() {
            Err(NetError::Unavailable) => {}
            Ok(mut n) => {
                let _ = n.interfaces().unwrap();
            }
            Err(e) => panic!("{e:?}"),
        }
    }
}
