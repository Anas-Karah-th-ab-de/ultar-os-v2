//! Installing a component: fetch and check its files, hand them to the service `foreign`
//! and follow its job to the end. Everything the service does is behind [`Foreign`], the
//! files behind [`FileSource`], so the whole run is tested without a bus or a server.

use super::fetch::{self, FileSource, Stop};
use super::{ComponentError, ComponentFiles, OpPhase};
use crate::action::StoreEvent;
use crate::error::{BackendError, StoreError};
use std::path::Path;
use std::sync::atomic::AtomicBool;

/// How the service answered the request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Started {
    /// The job runs.
    Job(u64),
    /// Another job runs.
    Busy,
    /// The service refused the request itself.
    Refused,
}

/// One step of the service's job.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JobStep {
    /// It waits for an administrator in the system dialog.
    Asking,
    /// It works (percent of the job).
    Working(u8),
    /// The area is in place (or already was this version).
    Done,
    /// The administrator did not confirm.
    Declined,
    /// It failed.
    Failed(ComponentError),
}

/// The service `foreign` as the Store uses it.
pub trait Foreign {
    /// Asks the service to install the component whose small file has this name
    /// (`foreign.runtime_update`). `Err`: the service was not reached.
    fn start(&self, package: &str) -> Result<Started, ComponentError>;
    /// The next step of `job`; `None`: the connection ended before the job did.
    fn next(&self, job: u64) -> Option<JobStep>;
}

/// What an installation needs besides the files' pins.
pub struct Run<'a> {
    /// Where the files come from.
    pub source: &'a dyn FileSource,
    /// The service.
    pub foreign: &'a dyn Foreign,
    /// The person's Downloads area (the service looks there).
    pub downloads: &'a Path,
    /// The device's trusted keys.
    pub trusted: &'a Path,
    /// Set when the person cancels.
    pub cancel: &'a AtomicBool,
}

fn component(e: ComponentError) -> StoreError {
    StoreError::Backend(BackendError::Component(e))
}

/// Whether the files stay in Downloads after this end: the person can simply try again
/// (nothing is fetched twice; a download that broke off continues). After any other end they are removed – the service has its
/// own checked copy, and a refused file is of no use.
fn keeps_files(result: &Result<(), StoreError>) -> bool {
    matches!(
        result,
        Err(StoreError::Backend(BackendError::Component(
            ComponentError::Busy
                | ComponentError::Declined
                | ComponentError::NoConfirmation
                | ComponentError::Download
                | ComponentError::NotWritten
        )))
    )
}

/// Follows the service's job to its end.
fn follow(
    run: &Run<'_>,
    app: &str,
    job: u64,
    send: &mut dyn FnMut(StoreEvent),
) -> Result<(), StoreError> {
    let phase = |phase, send: &mut dyn FnMut(StoreEvent)| {
        send(StoreEvent::Phase {
            app: app.to_string(),
            phase,
        });
    };
    let mut unpacking = false;
    loop {
        match run.foreign.next(job) {
            Some(JobStep::Asking) => {
                unpacking = false;
                phase(OpPhase::Confirm, send);
            }
            Some(JobStep::Working(percent)) => {
                if !unpacking {
                    unpacking = true;
                    phase(OpPhase::Unpack, send);
                }
                send(StoreEvent::Progress {
                    app: app.to_string(),
                    percent: Some(f32::from(percent.min(100)) / 100.0),
                });
            }
            Some(JobStep::Done) => return Ok(()),
            Some(JobStep::Declined) => return Err(component(ComponentError::Declined)),
            Some(JobStep::Failed(e)) => return Err(component(e)),
            None => return Err(StoreError::Backend(BackendError::Unreachable)),
        }
    }
}

/// Fetches, checks, hands over and follows; every step is reported through `send`, the end
/// as `OperationDone` – except after a cancel, which ends silently (the model already took
/// the operation away).
pub fn install_component(
    run: &Run<'_>,
    app: &str,
    files: &ComponentFiles,
    send: &mut dyn FnMut(StoreEvent),
) {
    let fetched = {
        let mut progress = |fraction: f32| {
            send(StoreEvent::Progress {
                app: app.to_string(),
                percent: Some(fraction),
            });
        };
        fetch::fetch_component(
            run.source,
            run.downloads,
            run.trusted,
            files,
            run.cancel,
            &mut progress,
        )
    };
    let result = match fetched {
        Err(Stop::Cancelled) => return,
        Err(Stop::Failed(e)) => Err(e),
        Ok(()) => {
            send(StoreEvent::Phase {
                app: app.to_string(),
                phase: OpPhase::Check,
            });
            match run.foreign.start(&files.package) {
                Ok(Started::Job(job)) => follow(run, app, job, send),
                Ok(Started::Busy) => Err(component(ComponentError::Busy)),
                Ok(Started::Refused) => Err(component(ComponentError::Failed)),
                Err(e) => Err(component(e)),
            }
        }
    };
    if !keeps_files(&result) {
        fetch::remove_files(run.downloads, files);
    }
    send(StoreEvent::OperationDone {
        app: app.to_string(),
        result,
    });
}
