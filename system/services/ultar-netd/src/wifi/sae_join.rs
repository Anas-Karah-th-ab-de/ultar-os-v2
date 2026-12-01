//! Joining with WPA3-Personal: the SAE exchange in authentication frames before the
//! association. The kernel sends and receives the frames; the exchange itself is
//! [`ultar_netproto::wpa::Sae`]. After it the join goes on like WPA2 with the key of the
//! exchange (association, 4-way handshake with protected management frames).

use super::core::WifiCore;
use super::join::{Join, Stage, ASSOCIATE_MS};
use ultar_bus::messages::net::JoinOutcome;
use ultar_hal_netlink::nl80211::{Bss, ConnectParams};
use ultar_hal_netlink::NetError;
use ultar_netproto::ie::{self, Security};
use ultar_netproto::wpa::rsn::supplicant_element_sae;
use ultar_netproto::wpa::sae::{SaeStep, ALGORITHM};
use ultar_netproto::wpa::{KeyMgmt, Pmk, Sae, WpaError};

/// Longest wait for the access point's answers in the SAE exchange.
pub const SAE_MS: u64 = 4_000;

/// The fields of an authentication frame after the 802.11 header: algorithm, transaction,
/// status, then the body.
fn auth_fields(frame: &[u8]) -> Option<AuthFrame<'_>> {
    let body = frame.get(24..).filter(|b| b.len() >= 6)?;
    let word = |o: usize| u16::from_le_bytes([body[o], body[o + 1]]);
    Some(AuthFrame {
        from: frame[10..16].try_into().ok()?,
        algorithm: word(0),
        transaction: word(2),
        status: word(4),
        body: &body[6..],
    })
}

/// An authentication frame, taken apart.
struct AuthFrame<'a> {
    from: [u8; 6],
    algorithm: u16,
    transaction: u16,
    status: u16,
    body: &'a [u8],
}

/// Transaction number and status in front of an SAE frame body, as the driver takes it.
fn auth_data(transaction: u16, body: &[u8]) -> Vec<u8> {
    let mut d = Vec::with_capacity(4 + body.len());
    d.extend_from_slice(&transaction.to_le_bytes());
    d.extend_from_slice(&0u16.to_le_bytes());
    d.extend_from_slice(body);
    d
}

impl WifiCore {
    /// Starts the SAE exchange of `j` with `bss`: the commit goes out.
    pub(super) fn start_sae(&mut self, mut j: Join, bss: Bss, password: &str, now: u64) {
        let (Some(d), Some(i)) = (self.driver.as_mut(), self.iface.as_ref()) else {
            return j.finish(JoinOutcome::NoDevice);
        };
        let mut random = [0u8; 64];
        if !(self.random)(&mut random) {
            return j.finish(JoinOutcome::Failed);
        }
        let Ok(sae) = Sae::new(password.as_bytes(), i.mac, bss.bssid, &random) else {
            return j.finish(JoinOutcome::BadPassword);
        };
        match d.authenticate(i.index, &bss, &j.ssid, &auth_data(1, &sae.commit(None))) {
            Ok(()) => {}
            // a driver that cannot send authentication frames: WPA3 is not possible with it
            Err(NetError::Unavailable) => {
                return self.sae_failed(j, &bss, JoinOutcome::Unsupported, now)
            }
            Err(_) => return self.sae_failed(j, &bss, JoinOutcome::Failed, now),
        }
        j.mgmt = KeyMgmt::Sae;
        j.stage = Stage::Sae {
            bss,
            sae: Box::new(sae),
        };
        j.deadline = now + SAE_MS;
        self.join = Some(j);
    }

    /// An authentication frame of the access point.
    pub(super) fn auth_frame(&mut self, frame: &[u8], now: u64) {
        let Some(f) = auth_fields(frame) else {
            return;
        };
        let Some(j) = self.join.take() else {
            return;
        };
        let (bss, mut sae) = match j.stage {
            Stage::Sae { bss, sae } => (bss, sae),
            stage => {
                self.join = Some(Join { stage, ..j });
                return;
            }
        };
        let mut j = Join {
            stage: Stage::WaitScan,
            ..j
        };
        if f.from != bss.bssid || f.algorithm != ALGORITHM {
            j.stage = Stage::Sae { bss, sae };
            self.join = Some(j);
            return;
        }
        let (Some(d), Some(i)) = (self.driver.as_mut(), self.iface.as_ref()) else {
            return j.finish(JoinOutcome::NoDevice);
        };
        // a refused confirm: the access point computed another key (the password differs)
        let step = match (f.transaction, f.status) {
            (2, s) if s != 0 => Err(WpaError::SaeConfirm),
            _ => sae.receive(f.transaction, f.status, f.body),
        };
        match step {
            Ok(SaeStep::Send { transaction, body }) => {
                let sent = d.authenticate(i.index, &bss, &j.ssid, &auth_data(transaction, &body));
                if sent.is_err() {
                    return self.sae_failed(j, &bss, JoinOutcome::Failed, now);
                }
                j.stage = Stage::Sae { bss, sae };
                self.join = Some(j);
            }
            Ok(SaeStep::Done { pmk, .. }) => self.sae_done(j, bss, pmk, now),
            // a frame out of order (a repeated commit): wait for the right one
            Err(WpaError::Unexpected) => {
                j.stage = Stage::Sae { bss, sae };
                self.join = Some(j);
            }
            Err(WpaError::SaeConfirm) => {
                j.stage = Stage::Sae { bss, sae };
                self.end_join(j, JoinOutcome::WrongPassword);
            }
            Err(_) => self.sae_failed(j, &bss, JoinOutcome::Refused, now),
        }
    }

    /// The exchange is through: the association with its key follows.
    fn sae_done(&mut self, mut j: Join, bss: Bss, pmk: Pmk, now: u64) {
        let (Some(d), Some(i)) = (self.driver.as_mut(), self.iface.as_ref()) else {
            return j.finish(JoinOutcome::NoDevice);
        };
        let params = ConnectParams {
            ssid: j.ssid.clone(),
            bssid: bss.bssid,
            freq_mhz: bss.freq_mhz,
            rsn: Some(supplicant_element_sae()),
        };
        if d.associate(i.index, &params).is_err() {
            return self.sae_failed(j, &bss, JoinOutcome::Failed, now);
        }
        j.stage = Stage::Associating {
            bss,
            pmk: Some(pmk),
        };
        j.deadline = now + ASSOCIATE_MS;
        self.join = Some(j);
    }

    /// SAE did not work with `bss` for another reason than the password: an access point that
    /// also offers WPA2 is joined that way, otherwise the join ends with `outcome`.
    pub(super) fn sae_failed(&mut self, mut j: Join, bss: &Bss, outcome: JoinOutcome, now: u64) {
        self.hang_up();
        j.stage = Stage::WaitScan;
        let wpa2 = ie::security(&bss.ies, bss.capability & 0x10 != 0) == Security::Wpa2Wpa3Personal;
        if j.no_sae || !wpa2 {
            return j.finish(outcome);
        }
        j.no_sae = true;
        j.mgmt = KeyMgmt::Psk;
        j.deadline = now + ASSOCIATE_MS;
        self.join = Some(j);
        // `select` ends the join itself when WPA2 is not possible either
        self.select(now);
    }
}
