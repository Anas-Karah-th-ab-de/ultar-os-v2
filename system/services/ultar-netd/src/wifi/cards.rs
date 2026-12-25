//! Several Wi-Fi cards (OFFEN-PLAN 8.2a): one [`WifiCore`] for each, all on the worker's thread. They
//! share the saved networks; no two of them are in the same network, and one the person left is not
//! joined again by another card.
//!
//! A command goes to the card it is about: a join to the one that is in this network already, else
//! to a free one, else to the one that sees the network best; a scan to all of them.

use super::cards_host::Own;
use super::choose;
use super::core::{Command, Joined, Reply, ScanAnswer, Seen, WifiCore};
use std::cmp::Reverse;
use std::os::fd::BorrowedFd;
use std::sync::{Arc, Mutex};
use ultar_bus::messages::net::{JoinOutcome, NetOutcome, WifiLink};
use ultar_hal_netlink::nl80211::WifiInterface;

/// Most cards driven at once.
pub const MOST: usize = 4;
/// Most events of one card handled in a row.
const AT_ONCE: usize = 64;

/// One card and its connection, as the service hears it.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Card {
    /// Interface name (`None`: there is no card, `link` says so).
    pub interface: Option<String>,
    /// Its connection.
    pub link: WifiLink,
    /// The access point of the connection.
    pub air: Option<Joined>,
}

/// Makes the core for one more card.
pub type Maker = Box<dyn FnMut() -> Option<WifiCore> + Send>;

/// The cards.
pub struct Cards {
    /// Never empty: without a card one core says so.
    pub(super) cores: Vec<WifiCore>,
    maker: Option<Maker>,
    /// The hotspot's network on one of them.
    pub(super) own: Own,
    /// Networks the person left on one card.
    left: Vec<Vec<u8>>,
}

impl Cards {
    /// `first` drives the first card, the cores of `maker` the others.
    pub fn new(first: WifiCore, maker: Option<Maker>) -> Cards {
        let mut cards = Cards {
            cores: vec![first],
            maker,
            own: Own::default(),
            left: Vec::new(),
        };
        cards.look();
        cards
    }

    /// The kernel's cards now: a core for each, none for one that is gone.
    pub fn look(&mut self) {
        let there = self.cores[0].interfaces();
        for core in &mut self.cores {
            // (one with a network of its own is no station's just now)
            let own = |i: &WifiInterface| self.own.card() == Some(i.name.as_str());
            let still = core
                .interface()
                .filter(|i| there.contains(i) || own(i))
                .cloned();
            core.hold(still);
        }
        for card in there {
            if self.cores.iter().any(|c| c.interface() == Some(&card)) {
                continue;
            }
            if let Some(free) = self.cores.iter_mut().find(|c| !c.present()) {
                free.hold(Some(card));
                free.care(self.own.care);
            } else if self.cores.len() < MOST {
                if let Some(mut core) = self.maker.as_mut().and_then(|m| m()) {
                    core.hold(Some(card));
                    core.roam.on = self.own.roaming;
                    core.care(self.own.care);
                    self.cores.push(core);
                }
            }
        }
        // (one stays, to say that there is no card)
        let mut kept = 0;
        let any = self.cores.iter().any(WifiCore::present);
        self.cores.retain(|c| {
            kept += 1;
            c.present() || !any && kept == 1
        });
    }

    /// Every card with its connection.
    pub fn status(&self) -> Vec<Card> {
        let one = |c: &WifiCore| Card {
            interface: c.interface().map(|i| i.name.clone()),
            link: c.status(),
            air: c.air(),
        };
        self.cores.iter().map(one).collect()
    }

    /// When [`Cards::tick`] must run.
    pub fn next_deadline(&self) -> Option<u64> {
        let cards = self.cores.iter().filter_map(WifiCore::next_deadline);
        cards.chain(self.own.next_deadline()).min()
    }

    /// Descriptors to wait on.
    pub fn fds(&self) -> Vec<BorrowedFd<'_>> {
        let radios = self.cores.iter().filter_map(|c| c.driver.as_ref()?.fd());
        let addresses = self.cores.iter().filter_map(|c| c.ip.fd());
        radios.chain(addresses).chain(self.own.fd()).collect()
    }

    /// Runs `f` on core `i`: it knows which networks are not its to join, and what it changed about
    /// the saved networks the others know afterwards.
    pub(super) fn on(&mut self, i: usize, f: impl FnOnce(&mut WifiCore)) {
        let held = self.cores.iter().enumerate().filter(|(k, _)| *k != i);
        let held = held.filter_map(|(_, c)| c.busy_with().map(<[u8]>::to_vec));
        let taken = held.chain(self.left.iter().cloned()).collect();
        self.cores[i].leave_alone(taken);
        f(&mut self.cores[i]);
        if self.cores[i].saved.take_changed() {
            for (k, c) in self.cores.iter_mut().enumerate() {
                if k != i {
                    c.saved.reload();
                }
            }
        }
    }

    /// Which card is to join `ssid`.
    fn card_for(&self, ssid: &[u8]) -> usize {
        if let Some(i) = self.card_in(ssid) {
            return i;
        }
        let key = |i: &usize| {
            let c = &self.cores[*i];
            let seen = c.seen();
            let signal = seen.iter().filter(|s| s.ssid == ssid);
            let best = signal
                .map(|s| choose::rank(s.bss.freq_mhz, s.bss.signal_mbm))
                .max();
            // (one that has not looked around yet may see it)
            let can = best.is_some() || seen.is_empty();
            (c.present(), can, c.busy_with().is_none(), best, Reverse(*i))
        };
        (0..self.cores.len()).max_by_key(key).unwrap_or(0)
    }

    /// The card in network `ssid` (or on its way there).
    fn card_in(&self, ssid: &[u8]) -> Option<usize> {
        self.cores.iter().position(|c| c.busy_with() == Some(ssid))
    }

    /// One command.
    pub fn command(&mut self, command: Command, now: u64) {
        let i = match &command {
            Command::Join { ssid, .. }
            | Command::JoinHidden { ssid, .. }
            | Command::JoinSignIn { ssid, .. } => {
                self.left.retain(|s| s != ssid);
                self.card_for(ssid)
            }
            Command::Forget(ssid, _) => self.card_in(ssid).unwrap_or(0),
            Command::Known(_) | Command::Saved(_) => 0,
            Command::SetAuto(..) => 0,
            Command::Cards => return self.look(),
            Command::Host(..) => return self.for_several(command, now),
            Command::Leave(..) | Command::Scan(_) | Command::Disconnect(_) => {
                return self.for_several(command, now)
            }
            Command::Radio(_) | Command::Roaming(_) | Command::Care(_) => {
                return self.for_several(command, now)
            }
        };
        self.on(i, |c| c.command(command, now));
    }

    /// The commands that are not one card's.
    fn for_several(&mut self, command: Command, now: u64) {
        match command {
            Command::Leave(ssid, reply) => {
                let Some(i) = self.card_in(&ssid) else {
                    return reply(NetOutcome::Failed);
                };
                self.left.push(ssid);
                self.on(i, |c| c.leave(JoinOutcome::Failed));
                reply(NetOutcome::Done);
            }
            Command::Scan(reply) => {
                let gather = Gather::new(self.cores.len(), reply);
                for i in 0..self.cores.len() {
                    let g = gather.clone();
                    let part = Box::new(move |a| Gather::take(&g, a));
                    self.on(i, |c| c.command(Command::Scan(part), now));
                }
            }
            Command::Disconnect(reply) => {
                let any = self.cores.iter().any(WifiCore::present);
                for i in 0..self.cores.len() {
                    let quiet = Box::new(|_| {});
                    self.on(i, |c| c.command(Command::Disconnect(quiet), now));
                }
                reply(if any {
                    NetOutcome::Done
                } else {
                    NetOutcome::NoDevice
                });
            }
            Command::Radio(on) => self.radio(on, now),
            Command::Roaming(on) => self.roaming(on),
            Command::Care(care) => {
                self.own.care = care;
                self.cores.iter_mut().for_each(|c| c.care(care));
            }
            Command::Host(order, plan) => self.host(order, plan, now),
            other => self.on(0, |c| c.command(other, now)),
        }
    }

    /// The events that wait at the cards, then their timers.
    pub fn tick(&mut self, now: u64) {
        for i in 0..self.cores.len() {
            for _ in 0..AT_ONCE {
                let driver = self.cores[i].driver.as_mut();
                let Some(e) = driver.and_then(|d| d.next_event().ok().flatten()) else {
                    break;
                };
                self.on(i, |c| c.event(e, now));
            }
            self.on(i, |c| c.tick(now));
        }
        self.tick_host(now);
    }

    /// The end: every connection is left.
    pub fn end(&mut self) {
        self.end_own();
        for c in &mut self.cores {
            c.leave(JoinOutcome::Failed);
        }
    }

    #[cfg(test)]
    pub(super) fn core(&mut self, i: usize) -> &mut WifiCore {
        &mut self.cores[i]
    }
}

/// One scan on every card, answered once.
struct Gather {
    left: usize,
    seen: Vec<Seen>,
    refused: Option<NetOutcome>,
    reply: Option<Reply<ScanAnswer>>,
}

impl Gather {
    fn new(cards: usize, reply: Reply<ScanAnswer>) -> Arc<Mutex<Gather>> {
        Arc::new(Mutex::new(Gather {
            left: cards,
            seen: Vec::new(),
            refused: None,
            reply: Some(reply),
        }))
    }

    fn take(this: &Mutex<Gather>, answer: ScanAnswer) {
        let Ok(mut g) = this.lock() else { return };
        g.left = g.left.saturating_sub(1);
        match answer {
            Ok(list) => {
                g.refused = Some(NetOutcome::Done);
                g.seen.extend(list);
            }
            Err(o) => {
                g.refused.get_or_insert(o);
            }
        }
        if g.left > 0 {
            return;
        }
        let Some(reply) = g.reply.take() else { return };
        reply(match g.refused.unwrap_or(NetOutcome::NoDevice) {
            NetOutcome::Done => Ok(merged(std::mem::take(&mut g.seen))),
            refusal => Err(refusal),
        });
    }
}

/// Each access point once: as the card sees it that hears it best, connected if any card is.
fn merged(mut list: Vec<Seen>) -> Vec<Seen> {
    list.sort_by_key(|s| Reverse(s.bss.signal_mbm));
    let mut out: Vec<Seen> = Vec::new();
    for s in list {
        match out.iter_mut().find(|o| o.bss.bssid == s.bss.bssid) {
            Some(o) => o.connected |= s.connected,
            None => out.push(s),
        }
    }
    out
}

#[cfg(test)]
#[path = "cards_tests.rs"]
pub(super) mod tests;
