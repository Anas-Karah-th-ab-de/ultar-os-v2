//! A fixed IPv4 address (or DHCP) on trial (`net.try_ipv4`, plan UI-UMBAU R6): set at once,
//! kept only after `net.keep_ipv4`; otherwise the service sets the previous configuration
//! again after [`IPV4_TRIAL_SECS`] (checked at every tick, so at most one tick later) or at
//! `net.revert_ipv4`. The trial is never written to the state file: a restart in the middle
//! brings the previous configuration back as well. `net.ipv4_trial` (retained) says which
//! interface waits and whether the last trial was taken back.

use super::{NetService, FIXED};
use crate::wired::Fixed;
use std::time::{Duration, Instant};
use ultar_bus::messages::net::{Ipv4Config, Ipv4Trial, NetOutcome, SetIpv4, IPV4_TRIAL_SECS};
use ultar_service::log::{Level, Record};
use ultar_svckit::{store, Bus};

/// How long a trial waits for "keep".
pub const TRIAL: Duration = Duration::from_secs(IPV4_TRIAL_SECS as u64);

/// The configuration on trial.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Pending {
    interface: String,
    previous: Ipv4Config,
    until: Instant,
}

/// The trial of the service and what `net.ipv4_trial` said last.
#[derive(Debug, Default)]
pub struct Trials {
    pending: Option<Pending>,
    reverted: bool,
    told: Option<Ipv4Trial>,
}

impl NetService {
    /// The configuration `interface` has outside a trial (the wish of the state file).
    fn wished(&self, interface: &str) -> Ipv4Config {
        (self.fixed.entries.iter())
            .find(|(n, _)| n == interface)
            .map_or(Ipv4Config::Dhcp, |(_, c)| c.clone())
    }

    /// `net.try_ipv4`: sets `c` on trial until `now` + [`TRIAL`]. A trial of another
    /// interface is taken back first; a second try of the same one keeps the first previous
    /// configuration.
    pub fn try_ipv4(&mut self, c: &SetIpv4, now: Instant) -> NetOutcome {
        if c.config == Ipv4Config::Renew {
            return NetOutcome::Failed;
        }
        let previous = match self.trial.pending.take() {
            Some(p) if p.interface == c.interface => p.previous,
            Some(other) => {
                self.restore(other);
                self.wished(&c.interface)
            }
            None => self.wished(&c.interface),
        };
        let outcome = self.set_ipv4(c);
        if outcome == NetOutcome::Done {
            self.trial.reverted = false;
            self.trial.pending = Some(Pending {
                interface: c.interface.clone(),
                previous,
                until: now + TRIAL,
            });
        }
        outcome
    }

    /// `net.keep_ipv4`: the configuration on trial of `interface` stays.
    pub fn keep_ipv4(&mut self, interface: &str) -> NetOutcome {
        match self.trial.pending.take() {
            Some(p) if p.interface == interface => NetOutcome::Done,
            other => {
                self.trial.pending = other;
                NetOutcome::Failed
            }
        }
    }

    /// `net.revert_ipv4`: the previous configuration of `interface` now.
    pub fn revert_ipv4(&mut self, interface: &str) -> NetOutcome {
        match self.trial.pending.take() {
            Some(p) if p.interface == interface => {
                self.restore(p);
                NetOutcome::Done
            }
            other => {
                self.trial.pending = other;
                NetOutcome::Failed
            }
        }
    }

    fn restore(&mut self, p: Pending) {
        let back = SetIpv4 {
            interface: p.interface,
            config: p.previous,
        };
        let _ = self.set_ipv4(&back);
        self.trial.reverted = true;
    }

    /// Takes a trial back whose time is up; `true` when it did.
    pub fn trial_due(&mut self, now: Instant) -> bool {
        match self.trial.pending.take() {
            Some(p) if now >= p.until => {
                self.restore(p);
                true
            }
            other => {
                self.trial.pending = other;
                false
            }
        }
    }

    /// What `net.ipv4_trial` says now.
    pub fn trial_state(&self) -> Ipv4Trial {
        Ipv4Trial {
            interface: self.trial.pending.as_ref().map(|p| p.interface.clone()),
            reverted: self.trial.reverted,
        }
    }

    /// The wishes as stored: a configuration on trial is stored as its previous one.
    pub(crate) fn fixed_to_store(&self) -> Fixed {
        let mut fixed = self.fixed.clone();
        if let Some(p) = &self.trial.pending {
            fixed.note(&p.interface, &p.previous);
        }
        fixed
    }

    /// Stores the wishes (without a trial) and tells `net.ipv4_trial` when it changed.
    pub(crate) fn store_fixed(&mut self, bus: &Bus<'_, Self>) {
        if store::save(&self.state_dir.join(FIXED), &self.fixed_to_store()).is_err() {
            bus.log(Record::new(Level::Warn, "netd.not_saved"));
        }
        let now = self.trial_state();
        if self.trial.told.as_ref() != Some(&now) {
            bus.retain(&now);
            self.trial.told = Some(now);
        }
    }
}

#[cfg(test)]
#[path = "trial_tests.rs"]
mod tests;
