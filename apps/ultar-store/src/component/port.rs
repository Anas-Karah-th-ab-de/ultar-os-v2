//! The service `foreign` over the bus (`ultar_bus::messages::foreign`): the Store asks for
//! the area's state and for an update from the files it downloaded, and follows the job on
//! `foreign.progress`. Nothing else of the service is reachable for the Store (bus policy).

use super::install::{Foreign, JobStep, Started};
use super::{ComponentError, RuntimeArea};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use ultar_bus::messages::foreign::{
    Failure, InstallOutcome, Progress, RuntimeState, RuntimeUpdate, Step,
};
use ultar_bus::{BusError, Client, TypedSubscription};

const CALL_TIMEOUT: Duration = Duration::from_secs(30);
/// How long the Store waits for one job: the administrator's answer and the unpacking of a
/// large area on a slow disk (the service's own limits are below it).
const JOB_LIMIT: Duration = Duration::from_secs(3 * 60 * 60);
/// How often the wait looks whether the bus is still there.
const LOOK: Duration = Duration::from_secs(2);

/// The area's state; `None`: the service is not reachable.
pub fn runtime_area(client: &Client) -> Option<RuntimeArea> {
    let reply = client.call(&RuntimeState {}, CALL_TIMEOUT).ok()?;
    Some(RuntimeArea {
        installed: reply.installed,
        version: reply.version,
        size_bytes: reply.size_bytes,
        windows: reply.windows,
        android: reply.android,
    })
}

/// What a failure of the service means for the person.
pub const fn failure(failure: Failure) -> ComponentError {
    match failure {
        Failure::Damaged => ComponentError::Damaged,
        // the area holds programs, or a part the component lacks
        Failure::Refused => ComponentError::Kept,
        Failure::Space => ComponentError::NoSpace,
        Failure::NotWritten => ComponentError::NotWritten,
        Failure::NoConfirmation => ComponentError::NoConfirmation,
        // the service found no component it accepts among the files
        Failure::Network => ComponentError::NotAccepted,
        Failure::NoPrograms
        | Failure::Launcher
        | Failure::SignerChanged
        | Failure::Older
        | Failure::Internal => ComponentError::Failed,
    }
}

/// One published step as the Store's.
pub const fn job_step(step: Step, percent: u8) -> JobStep {
    match step {
        Step::Confirm => JobStep::Asking,
        Step::Prepare | Step::Install | Step::Register => JobStep::Working(percent),
        Step::Done => JobStep::Done,
        Step::Cancelled => JobStep::Declined,
        Step::Failed(f) => JobStep::Failed(failure(f)),
    }
}

/// How the service's answer to the request reads.
pub const fn started(outcome: InstallOutcome) -> Started {
    match outcome {
        InstallOutcome::Started(job) => Started::Job(job),
        InstallOutcome::Busy => Started::Busy,
        InstallOutcome::NotAvailable | InstallOutcome::RuntimeMissing | InstallOutcome::Invalid => {
            Started::Refused
        }
    }
}

/// [`Foreign`] over the bus.
pub struct BusForeign<'a> {
    client: &'a Client,
    steps: Mutex<Option<TypedSubscription<Progress>>>,
}

impl<'a> BusForeign<'a> {
    /// Uses this connection (identity `app.store`).
    pub fn new(client: &'a Client) -> Self {
        Self {
            client,
            steps: Mutex::new(None),
        }
    }
}

impl Foreign for BusForeign<'_> {
    fn start(&self, package: &str) -> Result<Started, ComponentError> {
        // follow the steps before asking, so none is missed
        let steps = self
            .client
            .subscribe::<Progress>()
            .map_err(|_| ComponentError::NoService)?;
        if let Ok(mut slot) = self.steps.lock() {
            *slot = Some(steps);
        }
        let ask = RuntimeUpdate {
            package: package.to_owned(),
        };
        match self.client.call(&ask, CALL_TIMEOUT) {
            Ok(reply) => Ok(started(reply.outcome)),
            Err(_) => Err(ComponentError::NoService),
        }
    }

    fn next(&self, job: u64) -> Option<JobStep> {
        let slot = self.steps.lock().ok()?;
        let steps = slot.as_ref()?;
        let began = Instant::now();
        while began.elapsed() < JOB_LIMIT && self.client.is_connected() {
            match steps.recv_timeout(LOOK) {
                Ok(p) if p.job == job => return Some(job_step(p.step, p.percent)),
                Ok(_) | Err(BusError::Timeout) => {}
                Err(_) => return None,
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_services_words_become_the_stores() {
        assert_eq!(job_step(Step::Confirm, 5), JobStep::Asking);
        assert_eq!(job_step(Step::Install, 35), JobStep::Working(35));
        assert_eq!(job_step(Step::Done, 100), JobStep::Done);
        assert_eq!(job_step(Step::Cancelled, 5), JobStep::Declined);
        for (from, to) in [
            (Failure::Damaged, ComponentError::Damaged),
            (Failure::Refused, ComponentError::Kept),
            (Failure::Space, ComponentError::NoSpace),
            (Failure::NotWritten, ComponentError::NotWritten),
            (Failure::NoConfirmation, ComponentError::NoConfirmation),
            (Failure::Network, ComponentError::NotAccepted),
            (Failure::Internal, ComponentError::Failed),
        ] {
            assert_eq!(job_step(Step::Failed(from), 0), JobStep::Failed(to));
        }
        assert_eq!(started(InstallOutcome::Started(7)), Started::Job(7));
        assert_eq!(started(InstallOutcome::Busy), Started::Busy);
        assert_eq!(started(InstallOutcome::Invalid), Started::Refused);
    }
}
