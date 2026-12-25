//! The hotspot's network on one of the cards ([`super::host`]): that card is no station meanwhile,
//! for it the radio is off. When the network ends the card looks for its own networks again.

use super::cards::Cards;
use super::core::{Command, WifiCore};
use super::host::{self, HostDriver, NoHost, Plan, Point};
use std::os::fd::BorrowedFd;

/// Makes a driver for the network.
pub type HostMaker = Box<dyn FnMut() -> Option<Box<dyn HostDriver>> + Send>;

/// The network in the air, as the service hears it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hosting {
    /// The order this came of.
    pub order: u64,
    /// Its channel, or why there is none.
    pub channel: Result<u8, NoHost>,
    /// The devices that are in it.
    pub guests: Vec<[u8; 6]>,
}

/// What [`Cards`] knows of it.
#[derive(Default)]
pub(super) struct Own {
    maker: Option<HostMaker>,
    order: u64,
    point: Option<Point>,
    failed: Option<NoHost>,
    /// The person switched the radio off.
    radio_off: bool,
    /// The cards move on to better access points (one that comes later does, too).
    pub(super) roaming: bool,
    /// What they do beside connecting (that one, too).
    pub(super) care: super::care::Care,
}

impl Own {
    /// When it has to go on.
    pub(super) fn next_deadline(&self) -> Option<u64> {
        self.point.as_ref().map(Point::next_deadline)
    }

    /// Descriptor to wait on.
    pub(super) fn fd(&self) -> Option<BorrowedFd<'_>> {
        self.point.as_ref()?.fd()
    }

    /// The card it is on.
    pub(super) fn card(&self) -> Option<&str> {
        self.point.as_ref().map(|p| p.plan().interface.as_str())
    }
}

impl Cards {
    /// These cards can be access points with the drivers of `maker`.
    pub fn with_host(mut self, maker: HostMaker) -> Cards {
        self.own.maker = Some(maker);
        self
    }

    /// The network, or what became of the last order (`None`: none was wanted).
    pub fn hosting(&self) -> Option<Hosting> {
        let failed = self.own.failed.map(Err);
        let running = self.own.point.as_ref().map(|p| Ok(p.channel()));
        Some(Hosting {
            order: self.own.order,
            channel: running.or(failed)?,
            guests: self.own.point.as_ref().map(Point::open).unwrap_or_default(),
        })
    }

    fn core_of(&mut self, name: &str) -> Option<usize> {
        let is = |c: &WifiCore| c.interface().is_some_and(|i| i.name == name);
        self.cores.iter().position(is)
    }

    /// The radio is on for the station on card `name`, or not.
    fn station(&mut self, name: &str, on: bool, now: u64) {
        if let Some(i) = self.core_of(name) {
            self.on(i, |c| c.command(Command::Radio(on), now));
        }
    }

    /// The network of `plan`; `None`: none any more.
    pub(super) fn host(&mut self, order: u64, plan: Option<Plan>, now: u64) {
        // (a card that goes on with another network does not look around in between)
        let stays = plan.as_ref().map(|p| p.interface.clone());
        if stays.is_some() && stays.as_deref() == self.own.card() {
            self.end_own();
        }
        self.end_host(now);
        (self.own.order, self.own.failed) = (order, None);
        let Some(plan) = plan else { return };
        let near: Vec<_> = self
            .cores
            .iter()
            .flat_map(|c| host::near(&c.seen()))
            .collect();
        let card = plan.interface.clone();
        self.station(&card, false, now);
        let driver = self.own.maker.as_mut().and_then(|m| m());
        let made = driver
            .ok_or(NoHost::Unable)
            .and_then(|d| Point::begin(d, plan, &near, now));
        match made {
            Ok(p) => self.own.point = Some(p),
            Err(why) => self.no_host(&card, why, now),
        }
    }

    fn no_host(&mut self, card: &str, why: NoHost, now: u64) {
        self.own.failed = Some(why);
        self.station(card, !self.own.radio_off, now);
    }

    fn end_host(&mut self, now: u64) {
        if let Some(p) = self.own.point.take() {
            let card = p.plan().interface.clone();
            p.end();
            self.station(&card, !self.own.radio_off, now);
        }
    }

    /// The person's switch; a network of its own ends with the radio.
    pub(super) fn radio(&mut self, on: bool, now: u64) {
        self.own.radio_off = !on;
        if !on && self.own.point.is_some() {
            self.end_host(now);
            self.own.failed = Some(NoHost::Ended);
        }
        let lent = self.own.card().map(str::to_owned);
        for i in 0..self.cores.len() {
            if self.cores[i].interface().map(|c| &c.name) != lent.as_ref() || lent.is_none() {
                self.on(i, |c| c.command(Command::Radio(on), now));
            }
        }
    }

    /// Whether the cards move on to better access points of their network.
    pub(super) fn roaming(&mut self, on: bool) {
        self.own.roaming = on;
        self.cores.iter_mut().for_each(|c| c.roam.on = on);
    }

    /// The network goes on.
    pub(super) fn tick_host(&mut self, now: u64) {
        let Some(p) = &mut self.own.point else { return };
        p.tick(now);
        if p.over() {
            let card = p.plan().interface.clone();
            self.own.point = None;
            self.no_host(&card, NoHost::Ended, now);
        }
    }

    /// The end of the service.
    pub(super) fn end_own(&mut self) {
        if let Some(p) = self.own.point.take() {
            p.end();
        }
    }
}

#[cfg(test)]
#[path = "cards_host_tests.rs"]
mod tests;
