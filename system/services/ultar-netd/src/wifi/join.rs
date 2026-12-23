//! Joining a network and keeping the link: association, the WPA2 handshake,
//! keys, the port, DHCP, signal, and every way it ends.

use super::core::{Reply, WifiCore, SCAN_WAIT_MS};
use super::driver::WifiDriver;
use ultar_bus::messages::net::{JoinOutcome, WifiPhase};
use ultar_hal_netlink::nl80211::{Bss, ConnectParams};
use ultar_netproto::ie::{self, Security};
use ultar_netproto::wpa::rsn::{supplicant_element_matching, supplicant_element_sae};
use ultar_netproto::wpa::{GroupKey, KeyMgmt, Pmk, Sae, Step, Supplicant};
use zeroize::Zeroizing;

/// After message 4: the keys into the card (pairwise CCMP; group CCMP, or the TKIP group key
/// of a WPA/WPA2 mixed network; integrity group), then the port opens.
fn open_port(
    d: &mut dyn WifiDriver,
    index: u32,
    to: [u8; 6],
    tk: &[u8],
    group: &GroupKey,
    igtk: Option<&GroupKey>,
) -> bool {
    d.install_key(index, Some(to), 0, tk, &[0; 8]).is_ok()
        && d.install_key(index, None, group.index, &group.key, &group.rsc)
            .is_ok()
        && igtk.is_none_or(|k| d.install_key(index, None, k.index, &k.key, &k.rsc).is_ok())
        && d.authorize(index, to).is_ok()
}

/// Longest wait for the association.
pub const ASSOCIATE_MS: u64 = 8_000;
/// Longest wait for the handshake.
pub const HANDSHAKE_MS: u64 = 8_000;

/// Where a join is.
pub(super) enum Stage {
    WaitScan,
    /// The SAE exchange of WPA3 (authentication frames) runs.
    Sae {
        bss: Bss,
        sae: Box<Sae>,
    },
    Associating {
        bss: Bss,
        pmk: Option<Pmk>,
    },
    Handshake {
        bss: Bss,
        pmk: Pmk,
        sup: Box<Supplicant>,
        msg1: bool,
    },
}

/// A join in progress.
pub(super) struct Join {
    pub ssid: Vec<u8>,
    pub secret: Option<Zeroizing<String>>,
    pub remember: bool,
    pub reply: Option<Reply<JoinOutcome>>,
    pub stage: Stage,
    pub deadline: u64,
    /// Key management of the connection being made.
    pub mgmt: KeyMgmt,
    /// SAE failed with this network for another reason than the password: WPA2 is tried.
    pub no_sae: bool,
    /// Scans this join may still ask for when the network was not seen or the driver refused
    /// (right after a disconnect a scan can fail, and one scan can miss an access point).
    pub scans_left: u8,
    /// When the next of those scans starts.
    pub rescan_at: Option<u64>,
    /// A hidden network: probed for by name, with the security the person chose.
    pub hidden: Option<Security>,
}

/// Pause before a join's second scan (the driver finishes leaving the old network).
const RESCAN_MS: u64 = 400;

/// The RSN element this station sends to the WPA2-Personal network `bss`, in the association
/// request and again in message 2 (both must agree): CCMP pairwise, PSK, and the group cipher
/// the network uses (TKIP in a WPA/WPA2 mixed network - never the WPA element, never TKIP
/// pairwise).
fn own_rsn(bss: &Bss) -> Vec<u8> {
    supplicant_element_matching(&ie::find_raw(&bss.ies, ie::RSN).unwrap_or_default())
}

/// How a network is joined.
pub(super) enum Plan {
    Open,
    Psk(Pmk),
    Sae(Zeroizing<String>),
}

/// How long after leaving a network for a new join its disconnect event may still arrive.
const OWN_DISCONNECT_MS: u64 = 2_000;

impl Join {
    /// An automatic reconnection waiting for a scan.
    pub fn auto(now: u64) -> Join {
        Join {
            ssid: Vec::new(),
            secret: None,
            remember: false,
            reply: None,
            stage: Stage::WaitScan,
            deadline: now + SCAN_WAIT_MS + 1_000,
            mgmt: KeyMgmt::Psk,
            no_sae: false,
            scans_left: 1,
            rescan_at: None,
            hidden: None,
        }
    }

    pub fn phase(&self) -> WifiPhase {
        match self.stage {
            Stage::WaitScan => WifiPhase::Scanning,
            Stage::Sae { .. } => WifiPhase::Authenticating,
            Stage::Associating { .. } => WifiPhase::Associating,
            Stage::Handshake { .. } => WifiPhase::Authenticating,
        }
    }

    pub(super) fn finish(self, outcome: JoinOutcome) {
        if let Some(r) = self.reply {
            r(outcome);
        }
    }
}

impl WifiCore {
    /// Starts joining `ssid` (`reply`: `None` for an automatic one).
    pub(super) fn join_for(
        &mut self,
        ssid: Vec<u8>,
        secret: Option<Zeroizing<String>>,
        remember: bool,
        reply: Option<Reply<JoinOutcome>>,
        now: u64,
    ) {
        self.begin_join(ssid, secret, remember, reply, None, now);
    }

    /// Starts joining `ssid`, a hidden network of the security `hidden` when given (then a
    /// scan probes for its name, fresh results of a broadcast scan do not show it).
    pub(super) fn begin_join(
        &mut self,
        ssid: Vec<u8>,
        secret: Option<Zeroizing<String>>,
        remember: bool,
        reply: Option<Reply<JoinOutcome>>,
        hidden: Option<Security>,
        now: u64,
    ) {
        let refuse = |r: Option<Reply<JoinOutcome>>, o| {
            if let Some(r) = r {
                r(o);
            }
        };
        if self.iface.is_none() {
            return refuse(reply, JoinOutcome::NoDevice);
        }
        if !self.radio_on {
            return refuse(reply, JoinOutcome::RadioOff);
        }
        if self.join.as_ref().is_some_and(|j| j.reply.is_some()) {
            return refuse(reply, JoinOutcome::Busy);
        }
        if ssid.is_empty() || ssid.len() > ie::MAX_SSID {
            return refuse(reply, JoinOutcome::NotFound);
        }
        if let Some(old) = self.join.take() {
            self.end_join(old, JoinOutcome::Busy);
        }
        self.join = Some(Join {
            ssid,
            secret,
            remember,
            reply,
            stage: Stage::WaitScan,
            deadline: now + SCAN_WAIT_MS + 1_000,
            mgmt: KeyMgmt::Psk,
            no_sae: false,
            scans_left: 1,
            rescan_at: None,
            hidden,
        });
        if self.fresh(now) && hidden.is_none() {
            self.select(now);
        } else {
            self.start_scan(now);
        }
    }

    /// A scan ended: a join waiting for it goes on.
    pub(super) fn join_after_scan(&mut self, now: u64) {
        let Some(j) = &self.join else { return };
        if !matches!(j.stage, Stage::WaitScan) {
            return;
        }
        if j.ssid.is_empty() {
            self.join = None;
            if self.fresh(now) {
                self.auto_join_now(now);
            }
            return;
        }
        if self.fresh(now) {
            self.select(now);
        } else if let Some(j) = self.join.take() {
            self.scan_again_or(j, JoinOutcome::Failed, now);
        }
    }

    /// The join could not start (network not seen, scan or connect refused): one more scan a
    /// moment later, or the answer `outcome` when that was used up.
    fn scan_again_or(&mut self, mut j: Join, outcome: JoinOutcome, now: u64) {
        if j.scans_left == 0 {
            return j.finish(outcome);
        }
        j.scans_left -= 1;
        j.stage = Stage::WaitScan;
        j.rescan_at = Some(now + RESCAN_MS);
        j.deadline = now + RESCAN_MS + SCAN_WAIT_MS + 1_000;
        self.join = Some(j);
    }

    /// The pause before a join's second scan is over.
    pub(super) fn rescan_due(&mut self, now: u64) {
        let due = self
            .join
            .as_mut()
            .is_some_and(|j| j.rescan_at.is_some_and(|t| now >= t));
        if due {
            if let Some(j) = self.join.as_mut() {
                j.rescan_at = None;
            }
            self.start_scan(now);
            // a scan the driver refused again ended at once: the join goes on (and fails)
            if !self.scanning() {
                self.join_after_scan(now);
            }
        }
    }

    fn auto_join_now(&mut self, now: u64) {
        let best = self
            .seen()
            .into_iter()
            .filter(|s| s.known && s.security.joinable() && self.saved.choice(&s.ssid).auto_connect)
            .min_by_key(|s| (self.saved.rank(&s.ssid), -s.bss.signal_mbm));
        if let Some(s) = best {
            self.join_for(s.ssid, None, false, None, now);
        }
    }

    /// Whether `j` needs a secured network: a password was given or the saved entry has a key.
    fn secured(&self, j: &Join) -> bool {
        j.secret.is_some()
            || self.saved.password(&j.ssid).is_some()
            || self.saved.get(&j.ssid).is_some_and(|e| e.pmk.is_some())
    }

    /// The WPA2 key of `j`: from the password given now, else the saved one.
    fn psk_for(&self, j: &Join) -> Result<Pmk, JoinOutcome> {
        match &j.secret {
            Some(s) => Pmk::from_passphrase(s, &j.ssid).map_err(|_| JoinOutcome::BadPassword),
            None => self
                .saved
                .get(&j.ssid)
                .and_then(|e| e.pmk.clone())
                .ok_or(JoinOutcome::PasswordNeeded),
        }
    }

    /// The password of `j` for SAE: given now, else saved.
    fn password_for(&self, j: &Join) -> Option<Zeroizing<String>> {
        j.secret.clone().or_else(|| {
            self.saved
                .password(&j.ssid)
                .map(|p| Zeroizing::new(p.to_owned()))
        })
    }

    /// How `j` joins a network of `security`: WPA3 (SAE) where the network offers it and the
    /// password is known, WPA2 otherwise (a WPA/WPA2 mixed network is WPA2-Personal here: the
    /// same password, the same key).
    fn plan_for(&self, j: &Join, security: Security) -> Result<Plan, JoinOutcome> {
        match security {
            Security::Open if self.secured(j) => Err(JoinOutcome::NotFound),
            Security::Open => Ok(Plan::Open),
            Security::Wpa2Personal => self.psk_for(j).map(Plan::Psk),
            Security::Wpa2Wpa3Personal => match self.password_for(j).filter(|_| !j.no_sae) {
                Some(p) => Ok(Plan::Sae(p)),
                None => self.psk_for(j).map(Plan::Psk),
            },
            Security::Wpa3Personal => self
                .password_for(j)
                .map(Plan::Sae)
                .ok_or(JoinOutcome::PasswordNeeded),
            _ => Err(JoinOutcome::Unsupported),
        }
    }

    /// Chooses the access point of the name (a usable 5 GHz one before 2.4 GHz, then the
    /// strongest, see [`super::choose`]) and associates.
    pub(super) fn select(&mut self, now: u64) {
        let Some(mut j) = self.join.take() else {
            return;
        };
        // A network known with a key (or joined with a password now) is never joined
        // through an open access point of the same name (review security S-2: an "evil
        // twin" without encryption would get the traffic of a saved WPA2 network).
        let secured = self.secured(&j);
        let candidates = self
            .seen()
            .into_iter()
            .filter(|s| s.ssid == j.ssid && !(secured && s.security == Security::Open));
        let Some(best) = super::choose::best(candidates) else {
            return self.scan_again_or(j, JoinOutcome::NotFound, now);
        };
        // a hidden network chosen as open is not joined through a secured access point
        if j.hidden == Some(Security::Open) && best.security != Security::Open {
            return j.finish(JoinOutcome::PasswordNeeded);
        }
        let plan = match self.plan_for(&j, best.security) {
            Ok(p) => p,
            Err(o) => return j.finish(o),
        };
        if self.link.is_some() {
            self.own_disconnect_until = now + OWN_DISCONNECT_MS;
        }
        self.drop_link();
        let pmk = match plan {
            Plan::Sae(password) => return self.start_sae(j, best.bss, &password, now),
            Plan::Psk(pmk) => Some(pmk),
            Plan::Open => None,
        };
        j.mgmt = KeyMgmt::Psk;
        let params = ConnectParams {
            ssid: j.ssid.clone(),
            bssid: best.bss.bssid,
            freq_mhz: best.bss.freq_mhz,
            rsn: pmk.as_ref().map(|_| own_rsn(&best.bss)),
        };
        let (Some(d), Some(i)) = (self.driver.as_mut(), self.iface.as_ref()) else {
            return j.finish(JoinOutcome::NoDevice);
        };
        if d.connect(i.index, &params).is_err() {
            return self.scan_again_or(j, JoinOutcome::Failed, now);
        }
        j.stage = Stage::Associating { bss: best.bss, pmk };
        j.deadline = now + ASSOCIATE_MS;
        self.join = Some(j);
    }

    pub(super) fn hang_up(&mut self) {
        if let (Some(d), Some(i)) = (self.driver.as_mut(), self.iface.as_ref()) {
            let _ = d.disconnect(i.index);
        }
    }

    pub(super) fn end_join(&mut self, j: Join, outcome: JoinOutcome) {
        if !matches!(j.stage, Stage::WaitScan) {
            self.hang_up();
        }
        j.finish(outcome);
    }

    /// The association result.
    pub(super) fn associated(&mut self, status: u16, now: u64) {
        self.own_disconnect_until = 0;
        let Some(j) = self.join.take() else { return };
        match (j.stage, status) {
            (Stage::Associating { bss, pmk: None }, 0) => {
                let j = Join {
                    stage: Stage::WaitScan,
                    ..j
                };
                self.link_up(j, bss, None, None, now);
            }
            (
                Stage::Associating {
                    bss,
                    pmk: Some(pmk),
                },
                0,
            ) => {
                let j = Join {
                    stage: Stage::WaitScan,
                    ..j
                };
                self.start_handshake(j, bss, pmk, now);
            }
            (stage @ Stage::Associating { .. }, s) => {
                let j = Join { stage, ..j };
                let o = if s == u16::MAX {
                    JoinOutcome::Timeout
                } else {
                    JoinOutcome::Refused
                };
                self.end_join(j, o);
            }
            (stage, _) => self.join = Some(Join { stage, ..j }),
        }
    }

    fn start_handshake(&mut self, mut j: Join, bss: Bss, pmk: Pmk, now: u64) {
        let Some(mac) = self.iface.as_ref().map(|i| i.mac) else {
            return;
        };
        let mut snonce = [0u8; 32];
        if !(self.random)(&mut snonce) {
            return self.end_join(j, JoinOutcome::Failed);
        }
        let ap_rsn = ie::find_raw(&bss.ies, ie::RSN).unwrap_or_default();
        let sup = Supplicant::new(
            pmk.clone(),
            bss.bssid,
            mac,
            ap_rsn,
            match j.mgmt {
                KeyMgmt::Psk => own_rsn(&bss),
                KeyMgmt::Sae => supplicant_element_sae(),
            },
            snonce,
        )
        .with_key_mgmt(j.mgmt);
        j.stage = Stage::Handshake {
            bss,
            pmk,
            sup: Box::new(sup),
            msg1: false,
        };
        j.deadline = now + HANDSHAKE_MS;
        self.join = Some(j);
    }

    /// An EAPOL frame of the access point.
    pub(super) fn eapol(&mut self, from: [u8; 6], frame: &[u8], now: u64) {
        if let Some(Stage::Associating { bss, pmk: Some(_) }) = self.stage_of_join() {
            if bss.bssid == from {
                // The frame came before the association event.
                self.associated(0, now);
            }
        }
        if let Some(Stage::Handshake { bss, .. }) = self.stage_of_join() {
            if bss.bssid == from {
                return self.handshake(frame, now);
            }
        }
        self.rekey(from, frame);
    }

    fn handshake(&mut self, frame: &[u8], now: u64) {
        let Some(mut j) = self.join.take() else {
            return;
        };
        let Stage::Handshake {
            bss,
            pmk,
            mut sup,
            msg1,
        } = j.stage
        else {
            self.join = Some(j);
            return;
        };
        let step = sup.receive(frame);
        let (Some(d), Some(i)) = (self.driver.as_mut(), self.iface.as_ref()) else {
            return;
        };
        let to = bss.bssid;
        match step {
            Ok(Step::Send(reply)) => {
                let _ = d.send_eapol(i.index, to, &reply, false);
                j.stage = Stage::Handshake {
                    bss,
                    pmk,
                    sup,
                    msg1: true,
                };
                self.join = Some(j);
            }
            Ok(done @ Step::Complete { .. }) => {
                j.stage = Stage::WaitScan;
                self.handshake_done(j, bss, sup, pmk, done, now);
            }
            step @ (Ok(Step::Rekey { .. } | Step::Renewed { .. }) | Err(_)) => {
                if let Err(e) = step {
                    // The check a dropped frame failed (never key material): a handshake
                    // that then ends is explained in the service's log.
                    eprintln!(
                        "netd: wifi handshake: frame of {} bytes dropped: {e}",
                        frame.len()
                    );
                }
                j.stage = Stage::Handshake {
                    bss,
                    pmk,
                    sup,
                    msg1,
                };
                self.join = Some(j);
            }
        }
    }

    /// The handshake's last message (`done`, a [`Step::Complete`]): send the reply, open the
    /// port with the keys and bring the link up; if that fails, disconnect and give up. `j` is
    /// already past the handshake (`Stage::WaitScan`).
    fn handshake_done(
        &mut self,
        j: Join,
        bss: Bss,
        sup: Box<Supplicant>,
        pmk: Pmk,
        done: Step,
        now: u64,
    ) {
        let Step::Complete {
            reply,
            tk,
            group,
            igtk,
        } = done
        else {
            return;
        };
        let (Some(d), Some(i)) = (self.driver.as_mut(), self.iface.as_ref()) else {
            return;
        };
        let to = bss.bssid;
        let ok = d.send_eapol(i.index, to, &reply, false).is_ok()
            && open_port(d.as_mut(), i.index, to, &tk, &group, igtk.as_ref());
        if ok {
            self.link_up(j, bss, Some(sup), Some(pmk), now);
        } else {
            let _ = d.disconnect(i.index);
            j.finish(JoinOutcome::Failed);
        }
    }

    /// The access point or the kernel ended the connection.
    pub(super) fn disconnected(&mut self, _reason: u16, now: u64) {
        if now < self.own_disconnect_until {
            self.own_disconnect_until = 0;
            return;
        }
        if let Some(j) = self.join.take() {
            let outcome = match &j.stage {
                Stage::Handshake { msg1: true, .. } => JoinOutcome::WrongPassword,
                Stage::Handshake { .. } | Stage::Associating { .. } | Stage::Sae { .. } => {
                    JoinOutcome::Refused
                }
                Stage::WaitScan => {
                    self.join = Some(j);
                    return;
                }
            };
            return j.finish(outcome);
        }
        if self.link.is_some() {
            self.drop_link();
            self.reconnect_soon(now);
        }
    }

    /// A join took too long.
    pub(super) fn join_timed_out(&mut self, now: u64) {
        let Some(j) = self.join.take() else { return };
        let j = match j.stage {
            Stage::Sae { bss, .. } => {
                let j = Join {
                    stage: Stage::WaitScan,
                    ..j
                };
                return self.sae_failed(j, &bss, JoinOutcome::Timeout, now);
            }
            stage => Join { stage, ..j },
        };
        let outcome = match &j.stage {
            Stage::Handshake { msg1: true, .. } => JoinOutcome::WrongPassword,
            _ => JoinOutcome::Timeout,
        };
        self.end_join(j, outcome);
    }

    /// Ends a join (answered with `outcome`) and the link.
    pub(super) fn leave(&mut self, outcome: JoinOutcome) {
        if let Some(j) = self.join.take() {
            self.end_join(j, outcome);
        }
        self.drop_link();
    }
}
