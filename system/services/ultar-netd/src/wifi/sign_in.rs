//! Joining a network that asks for a sign-in (WPA2/WPA3-Enterprise, OFFEN-PLAN 8.5): associated,
//! the access point passes the packets of a server on; the key of the sign-in then takes the place
//! of the password's, and the join goes on with the 4-way handshake. A server may ask again while
//! the device is connected (once a day, or when the person's access ends): the same, without a
//! break.

use super::core::{Command, Reply, WifiCore};
use super::join::{Given, Join, Stage};
use crate::sign_in::{eap_of, Attempt, Went, START_FRAME};
use ultar_bus::messages::eap::MasterKey;
use ultar_bus::messages::net::{JoinOutcome, SignIn, SignInProblem};
use ultar_hal_netlink::nl80211::Bss;
use ultar_netproto::ie;
use ultar_netproto::wpa::rsn::RsnInfo;
use ultar_netproto::wpa::{KeyMgmt, Pmk};

/// Longest wait for a sign-in: a server far away, a chain of large certificates in small pieces.
pub const SIGN_IN_MS: u64 = 30_000;
/// The access point has this long to begin; then the device asks it to.
pub const START_AFTER_MS: u64 = 1_500;

/// How a join with a sign-in went.
pub type SignInAnswer = (JoinOutcome, Option<SignInProblem>);

/// The key management this device uses at `bss` (`None`: only in ways it does not speak).
pub(super) fn mgmt_of(bss: &Bss) -> Option<KeyMgmt> {
    let rsn = ie::find_raw(&bss.ies, ie::RSN)?;
    RsnInfo::parse(&rsn).ok()?.enterprise()
}

/// What a join says to a caller that only knows passwords.
fn outcome(p: SignInProblem) -> JoinOutcome {
    match p {
        SignInProblem::Refused => JoinOutcome::WrongPassword,
        SignInProblem::Incomplete => JoinOutcome::PasswordNeeded,
        SignInProblem::NoService => JoinOutcome::Failed,
        _ => JoinOutcome::Refused,
    }
}

fn pmk_of(key: &MasterKey) -> Pmk {
    Pmk::from_bytes(key.0)
}

/// The sign-in at the network that is joined or connected.
#[derive(Default)]
pub(super) struct AtNetwork {
    attempt: Attempt,
    /// When the access point is asked to begin.
    start_at: Option<u64>,
    /// What the last one stopped at.
    pub problem: Option<SignInProblem>,
}

impl WifiCore {
    /// `net.join_sign_in`.
    pub(super) fn join_with(
        &mut self,
        ssid: Vec<u8>,
        sign_in: Box<SignIn>,
        remember: bool,
        reply: Reply<SignInAnswer>,
        now: u64,
    ) {
        let problem = self.problem.clone();
        let answer = Box::new(move |o| {
            // (what an earlier join stopped at has nothing to do with this one)
            let p = problem.lock().ok().and_then(|mut p| p.take());
            let stopped = matches!(o, JoinOutcome::Connected | JoinOutcome::Busy);
            reply((o, p.filter(|_| !stopped)));
        });
        let running = self.join.as_ref().is_some_and(|j| j.reply.is_some());
        if let Ok(mut p) = self.problem.lock().map(|p| (!running).then_some(p)) {
            if let Some(p) = p.as_mut() {
                **p = None;
            }
        }
        self.join_for(ssid, Given::SignIn(sign_in), remember, Some(answer), now);
    }

    /// The sign-in for the network of `j`: given now, else saved.
    pub(super) fn sign_in_for<'a>(&'a self, j: &'a Join) -> Option<&'a SignIn> {
        j.sign_in
            .as_deref()
            .or_else(|| self.saved.sign_in(&j.ssid))
    }

    /// Associated with a network that asks for a sign-in: the server's packets come.
    pub(super) fn start_sign_in(&mut self, mut j: Join, bss: Bss, now: u64) {
        self.at_network = AtNetwork {
            start_at: Some(now + START_AFTER_MS),
            ..AtNetwork::default()
        };
        j.stage = Stage::SignIn { bss };
        j.deadline = now + SIGN_IN_MS;
        self.join = Some(j);
    }

    /// When the access point has to be asked to begin.
    pub(super) fn sign_in_deadline(&self) -> Option<u64> {
        let waits = matches!(self.stage_of_join(), Some(Stage::SignIn { .. }));
        self.at_network.start_at.filter(|_| waits)
    }

    /// The access point has not begun by itself.
    pub(super) fn sign_in_due(&mut self, now: u64) {
        if self.sign_in_deadline().is_none_or(|t| now < t) {
            return;
        }
        self.at_network.start_at = None;
        if let Some(Stage::SignIn { bss }) = self.stage_of_join() {
            let to = bss.bssid;
            self.send_eapol(to, &START_FRAME, false);
        }
    }

    fn send_eapol(&mut self, to: [u8; 6], frame: &[u8], encrypt: bool) {
        if let (Some(d), Some(i)) = (self.driver.as_mut(), self.iface.as_ref()) {
            let _ = d.send_eapol(i.index, to, frame, encrypt);
        }
    }

    /// A frame of the server while the device joins; `true`: it was one.
    pub(super) fn sign_in_frame(&mut self, from: [u8; 6], frame: &[u8], now: u64) -> bool {
        let Some(packet) = eap_of(frame) else {
            return false;
        };
        let Some(j) = self.join.take() else {
            return self.asked_again(from, packet);
        };
        let Stage::SignIn { bss } = &j.stage else {
            self.join = Some(j);
            return true;
        };
        let bss = bss.clone();
        let Some(sign_in) = self.sign_in_for(&j).cloned().filter(|_| bss.bssid == from) else {
            self.join = Some(j);
            return true;
        };
        self.at_network.start_at = None;
        let at = &mut self.at_network;
        match at.attempt.packet(self.helper.as_mut(), &sign_in, packet) {
            Went::On(answer) => {
                if let Some(a) = answer {
                    self.send_eapol(from, &a, false);
                }
                self.join = Some(j);
            }
            Went::Done(key) => self.start_handshake(j, bss, pmk_of(&key), now),
            Went::Failed(p, answer) => {
                if let Some(a) = answer {
                    self.send_eapol(from, &a, false);
                }
                // (only the kind of problem: neither the name nor the server)
                eprintln!("netd: wifi sign-in failed: {p:?}");
                self.note_problem(p);
                self.end_join(j, outcome(p));
            }
        }
        true
    }

    fn note_problem(&mut self, p: SignInProblem) {
        self.at_network.problem = Some(p);
        if let Ok(mut shared) = self.problem.lock() {
            *shared = Some(p);
        }
    }

    /// The server asks a connected device again.
    fn asked_again(&mut self, from: [u8; 6], packet: &[u8]) -> bool {
        let Some(link) = self.link.as_mut().filter(|l| l.bssid == from) else {
            return true;
        };
        let Some(sign_in) = link.sign_in.clone() else {
            return true;
        };
        let at = &mut self.at_network;
        match at.attempt.packet(self.helper.as_mut(), &sign_in, packet) {
            Went::On(Some(a)) | Went::Failed(_, Some(a)) => self.send_eapol(from, &a, true),
            Went::Done(key) => {
                if let Some(s) = link.sup.as_mut() {
                    s.renew_pmk(pmk_of(&key));
                }
            }
            // refused: the access point ends the connection itself
            Went::On(None) | Went::Failed(_, None) => {}
        }
        true
    }

    /// The join or the link is over: so is a sign-in that was under way.
    pub(super) fn end_sign_in(&mut self) {
        self.at_network.attempt.end(self.helper.as_mut());
        self.at_network.start_at = None;
    }
}

/// The command of `net.join_sign_in`.
pub fn command(
    ssid: Vec<u8>,
    sign_in: SignIn,
    remember: bool,
    reply: Reply<SignInAnswer>,
) -> Command {
    Command::JoinSignIn {
        ssid,
        sign_in: Box::new(sign_in),
        remember,
        reply,
    }
}
