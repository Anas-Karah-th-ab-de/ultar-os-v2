//! An installation the person cancels while the launcher works on it (`launcher.install_cancel`,
//! OFFEN-PLAN 2.6a (3)): the installation looks at its mark wherever it can still go back
//! without having changed anything – after the check of the package, after the question to an
//! administrator and after the unpacking (what was unpacked is removed again).

use crate::error::LaunchError;
use crate::launcher::{lock, Launcher};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// The installations that run, by their package as the caller named it.
#[derive(Default)]
pub(crate) struct Running(Mutex<Vec<(String, Arc<AtomicBool>)>>);

/// One running installation; it is forgotten when this goes.
pub(crate) struct Mark<'a> {
    running: &'a Running,
    cancelled: Arc<AtomicBool>,
}

impl Running {
    /// The installation of `package` begins.
    pub(crate) fn begin(&self, package: &str) -> Mark<'_> {
        let cancelled = Arc::new(AtomicBool::new(false));
        lock(&self.0).push((package.to_owned(), Arc::clone(&cancelled)));
        Mark {
            running: self,
            cancelled,
        }
    }

    /// Cancels every installation of `package`; whether there was one.
    pub(crate) fn cancel(&self, package: &str) -> bool {
        let mut found = false;
        for (_, mark) in lock(&self.0).iter().filter(|(p, _)| p == package) {
            mark.store(true, Ordering::SeqCst);
            found = true;
        }
        found
    }
}

impl Mark<'_> {
    /// `Declined` once the person cancelled.
    pub(crate) fn go_on(&self) -> Result<(), LaunchError> {
        match self.cancelled.load(Ordering::SeqCst) {
            true => Err(LaunchError::Declined),
            false => Ok(()),
        }
    }
}

impl Drop for Mark<'_> {
    fn drop(&mut self) {
        lock(&self.running.0).retain(|(_, mark)| !Arc::ptr_eq(mark, &self.cancelled));
    }
}

impl Launcher {
    /// `launcher.install_cancel`: whether an installation of `package` runs.
    pub fn install_cancel(&self, package: &str) -> bool {
        self.running.cancel(package)
    }
}
