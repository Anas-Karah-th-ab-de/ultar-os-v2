//! The recurring health check of active drivers (OFFEN-PLAN 4.17): a driver that worked when it
//! was loaded can stop working later. Every active device is asked again from time to time; one
//! bad answer only makes the next look come sooner, a second one in a row takes the driver off
//! the device and searches for the next that works, as after a failed start.

use crate::error::DevdError;
use crate::fsm::{Phase, Signal};
use crate::manager::DeviceManager;
use crate::probe::RunEnd;
use crate::traits::{CapabilitySink, ChoiceStore, DriverLoader, HealthCheck, HealthVerdict};
use crate::types::{DriverKey, FailureReason, HealthFailure, ProbeReport};
use std::time::Duration;
use ultar_driverpkg::Candidate;

/// Time between two looks while every driver works.
pub const HEALTH_INTERVAL: Duration = Duration::from_secs(600);
/// Time until the next look after a bad answer.
pub const HEALTH_RETRY: Duration = Duration::from_secs(30);
/// Bad answers in a row that end a driver.
pub const HEALTH_STRIKES: u32 = 2;

/// What one look at the active drivers found.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RecheckResult {
    /// Devices whose driver answered badly, but not yet often enough in a row.
    pub suspect: Vec<String>,
    /// Devices that lost their driver (or went away), with what followed.
    pub changed: Vec<ProbeReport>,
}

impl RecheckResult {
    /// When to look again.
    pub fn next(&self) -> Duration {
        if self.suspect.is_empty() {
            HEALTH_INTERVAL
        } else {
            HEALTH_RETRY
        }
    }
}

impl<L: DriverLoader, H: HealthCheck, S: ChoiceStore, K: CapabilitySink> DeviceManager<L, H, S, K> {
    /// Checks every active device once more.
    pub fn recheck(&mut self) -> Result<RecheckResult, DevdError> {
        let mut result = RecheckResult::default();
        let active: Vec<(String, Candidate)> = self
            .devices
            .iter()
            .filter(|(_, record)| record.phase == Phase::Active)
            .filter_map(|(address, record)| Some((address.clone(), record.active.clone()?)))
            .collect();
        for (address, driver) in active {
            let device = self.device(&address)?;
            match self.health.check(&device, &driver) {
                HealthVerdict::Healthy(_) => {
                    self.strikes.remove(&address);
                }
                HealthVerdict::DeviceGone => {
                    let mut report = ProbeReport::new(&address);
                    self.remove(&address, &mut report)?;
                    self.persist(&mut report);
                    result.changed.push(report);
                }
                HealthVerdict::Unhealthy(failure) => {
                    let strikes = self.strikes.entry(address.clone()).or_insert(0);
                    *strikes += 1;
                    if *strikes < HEALTH_STRIKES {
                        result.suspect.push(address);
                    } else {
                        result
                            .changed
                            .push(self.give_up(&address, &driver, failure)?);
                    }
                }
            }
        }
        Ok(result)
    }

    /// The active driver of `address` no longer works: it is quarantined for this device, and the
    /// other fitting drivers are tried.
    fn give_up(
        &mut self,
        address: &str,
        driver: &Candidate,
        failure: HealthFailure,
    ) -> Result<ProbeReport, DevdError> {
        self.strikes.remove(address);
        let device = self.device(address)?;
        let identity = device.identity();
        let mut report = ProbeReport::new(address);
        self.step(address, Signal::SwitchRequested, &mut report)?;
        self.deactivate(address);
        let failed = DriverKey::of(driver);
        self.state
            .quarantine_driver(&identity, failed.clone(), FailureReason::Health(failure));
        let snapshot = self.state.quarantine.clone();
        let order: Vec<Candidate> = self
            .candidates_for(&device)
            .into_iter()
            .filter(|c| {
                self.state
                    .quarantined(&identity, &DriverKey::of(c))
                    .is_none()
            })
            .collect();
        let end = self.run(address, &order, &mut report)?;
        debug_assert!(end != RunEnd::Active || report.active.as_ref() != Some(&failed));
        self.finish(address, end, snapshot, &mut report)?;
        self.persist(&mut report);
        Ok(report)
    }
}
