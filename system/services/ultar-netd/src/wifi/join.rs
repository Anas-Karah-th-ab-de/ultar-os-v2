//! Joining a network and keeping the link: association, the WPA2 handshake,
//! keys, the port, DHCP, signal, and every way it ends.

use super::core::{Reply, Seen, WifiCore, SCAN_WAIT_MS};
use ultar_bus::messages::net::{JoinOutcome, SignIn, WifiPhase};
use ultar_hal_netlink::nl80211::{Bss, ConnectParams};
use ultar_netproto::ie::{self, Security};
use ultar_netproto::wpa::rsn::{
    supplicant_element_eap, supplicant_element_matching, supplicant_element_sae,
};
use ultar_netproto::wpa::{KeyMgmt, Pmk, Sae, Supplicant};
use zeroize::Zeroizing;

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
    /// The server behind the access point is spoken to (802.1X).
    SignIn {
        bss: Bss,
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
    /// The sign-in given with this join (802.1X).
    pub sign_in: Option<Box<SignIn>>,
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
pub(super) fn own_rsn(bss: &Bss, mgmt: KeyMgmt) -> Vec<u8> {
    let theirs = ie::find_raw(&bss.ies, ie::RSN).unwrap_or_default();
    match mgmt {
        KeyMgmt::Sae => supplicant_element_sae(),
        KeyMgmt::Psk => supplicant_element_matching(&theirs),
        KeyMgmt::Eap | KeyMgmt::EapSha256 => supplicant_element_eap(&theirs, mgmt),
    }
}

/// What the caller gave for the network.
pub(super) enum Given {
    /// Nothing: it is open, or saved.
    Nothing,
    Password(Zeroizing<String>),
    SignIn(Box<SignIn>),
}

impl From<Option<Zeroizing<String>>> for Given {
    fn from(p: Option<Zeroizing<String>>) -> Given {
        p.map_or(Given::Nothing, Given::Password)
    }
}

/// How a network is joined.
pub(super) enum Plan {
    Open,
    Psk(Pmk),
    Sae(Zeroizing<String>),
    /// A sign-in, then the handshake with this key management.
    SignIn(KeyMgmt),
}

/// How long after leaving a network for a new join its disconnect event may still arrive.
const OWN_DISCONNECT_MS: u64 = 2_000;

impl Join {
    /// An automatic reconnection waiting for a scan.
    pub fn auto(now: u64) -> Join {
        Join {
            ssid: Vec::new(),
            secret: None,
            sign_in: None,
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
            Stage::SignIn { .. } | Stage::Handshake { .. } => WifiPhase::Authenticating,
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
        given: Given,
        remember: bool,
        reply: Option<Reply<JoinOutcome>>,
        now: u64,
    ) {
        self.begin_join(ssid, given, remember, reply, None, now);
    }

    /// Starts joining `ssid`, a hidden network of the security `hidden` when given (then a
    /// scan probes for its name, fresh results of a broadcast scan do not show it).
    pub(super) fn begin_join(
        &mut self,
        ssid: Vec<u8>,
        given: Given,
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
        let (secret, sign_in) = match given {
            Given::Nothing => (None, None),
            Given::Password(p) => (Some(p), None),
            Given::SignIn(s) => (None, Some(s)),
        };
        self.join = Some(Join {
            ssid,
            secret,
            sign_in,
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

    pub(super) fn auto_join_now(&mut self, now: u64) {
        let best = self
            .seen()
            .into_iter()
            .filter(|s| self.joins_by_itself(s, now))
            .min_by_key(|s| (self.saved.rank(&s.ssid), -s.bss.signal_mbm));
        if let Some(s) = best {
            self.join_for(s.ssid, Given::Nothing, false, None, now);
        }
    }

    /// Whether `j` needs a secured network: a password was given or the saved entry has a key.
    fn secured(&self, j: &Join) -> bool {
        j.secret.is_some()
            || self.saved.password(&j.ssid).is_some()
            || self.saved.get(&j.ssid).is_some_and(|e| e.pmk.is_some())
            || self.sign_in_for(j).is_some()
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
    fn plan_for(&self, j: &Join, seen: &super::Seen) -> Result<Plan, JoinOutcome> {
        // a network known with a sign-in is joined with it or not at all
        if self.sign_in_for(j).is_some() && seen.security != Security::Enterprise {
            return Err(JoinOutcome::NotFound);
        }
        match seen.security {
            Security::Enterprise if self.sign_in_for(j).is_none() => {
                Err(JoinOutcome::PasswordNeeded)
            }
            Security::Enterprise => super::sign_in::mgmt_of(&seen.bss)
                .map(Plan::SignIn)
                .ok_or(JoinOutcome::Unsupported),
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
        let ours = |s: &Seen| s.ssid == j.ssid && !(secured && s.security == Security::Open);
        let candidates: Vec<Seen> = self.seen().into_iter().filter(ours).collect();
        let Some(best) = self.roam.pick(&candidates, now) else {
            return self.scan_again_or(j, JoinOutcome::NotFound, now);
        };
        // a hidden network chosen as open is not joined through a secured access point
        if j.hidden == Some(Security::Open) && best.security != Security::Open {
            return j.finish(JoinOutcome::PasswordNeeded);
        }
        let plan = match self.plan_for(&j, &best) {
            Ok(p) => p,
            Err(o) => return j.finish(o),
        };
        if self.link.is_some() {
            self.own_disconnect_until = now + OWN_DISCONNECT_MS;
        }
        self.drop_link();
        j.mgmt = KeyMgmt::Psk;
        let pmk = match plan {
            Plan::Sae(password) => return self.start_sae(j, best.bss, &password, now),
            Plan::Psk(pmk) => Some(pmk),
            Plan::SignIn(mgmt) => {
                j.mgmt = mgmt;
                None
            }
            Plan::Open => None,
        };
        let params = ConnectParams {
            ssid: j.ssid.clone(),
            bssid: best.bss.bssid,
            freq_mhz: best.bss.freq_mhz,
            rsn: (pmk.is_some() || j.mgmt.enterprise()).then(|| own_rsn(&best.bss, j.mgmt)),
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
            self.end_sign_in();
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
                if j.mgmt.enterprise() {
                    self.start_sign_in(j, bss, now);
                } else {
                    self.link_up(j, bss, None, None, now);
                }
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

    /// The access point or the kernel ended the connection.
    pub(super) fn disconnected(&mut self, _reason: u16, now: u64) {
        if now < self.own_disconnect_until {
            self.own_disconnect_until = 0;
            return;
        }
        if let Some(j) = self.join.take() {
            let outcome = match &j.stage {
                Stage::Handshake { msg1: true, .. } => JoinOutcome::WrongPassword,
                Stage::Handshake { .. }
                | Stage::Associating { .. }
                | Stage::SignIn { .. }
                | Stage::Sae { .. } => JoinOutcome::Refused,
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
