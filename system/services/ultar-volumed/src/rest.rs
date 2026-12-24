//! The service runs only while a drive that can be pulled out is there, and for a moment after
//! a call, a drive that is put in, a person who signs in, or its timer (OFFEN-PLAN 3.6; `wake`
//! and `idle_stop` of its service file). What the next run must still know is kept in a folder
//! that ends with the system (`--run-dir`): which drives were there when nobody had put one in
//! yet – else a stick that wakes the service would count as one that was always there, and get
//! no notice –, and that the warning about the full disk was given.

use crate::jobs::Jobs;
use crate::present::Present;
use std::path::{Path, PathBuf};
use ultar_hal_linux::block::Volume;
use ultar_hal_linux::medium::Medium;
use ultar_svckit::store;

/// What one run of the service leaves to the next.
#[derive(Default)]
pub(crate) struct Memory {
    /// The drives that were already there at the first look.
    pub present: Present,
    /// The periodic work.
    pub jobs: Jobs,
    /// A drive that can be pulled out is there; that it is gone shows only by looking.
    pub removable: bool,
    /// Where it is kept (`None`: nowhere, every run begins anew).
    file: Option<PathBuf>,
}

impl Memory {
    /// What the last run left in `dir`. The file is taken away: a run that crashes leaves
    /// nothing, and the next one looks for itself.
    pub fn open(dir: &Path) -> Self {
        let file = dir.join("state");
        let (present, jobs) = store::load(&file).unwrap_or_default();
        let _ = std::fs::remove_file(&file);
        Self {
            present,
            jobs,
            removable: false,
            file: Some(file),
        }
    }

    /// Keeps it for the next run. Not written: a stick put in then gets no notice.
    pub fn keep(&self) {
        if let Some(file) = &self.file {
            let _ = store::save(file, &(&self.present, &self.jobs));
        }
    }

    /// One look: the partitions this service mounts, and the drives the kernel mounted itself
    /// (writable or not).
    pub fn look(&mut self, own: &[Volume], kernel: &[(String, bool)]) {
        let ids = own.iter().map(|v| v.device.clone());
        let ids = ids.chain(kernel.iter().map(|(name, _)| crate::state::kern_id(name)));
        self.present.look(ids);
        self.removable = own.iter().any(|v| !v.fixed)
            || (kernel.iter()).any(|(name, rw)| *rw || Medium::of_kernel_mount(name).removable());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mounts(list: &[(&str, bool)]) -> Vec<(String, bool)> {
        list.iter().map(|(n, rw)| ((*n).to_owned(), *rw)).collect()
    }

    #[test]
    fn the_stick_that_wakes_the_service_is_put_in_and_not_always_there() {
        let dir = std::env::temp_dir().join(format!("volumed-rest-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut first = Memory::open(&dir);
        first.look(&[], &mounts(&[("nvme0-2048", false)]));
        assert!(!first.removable, "a built-in disk is never pulled out");
        assert_eq!(first.jobs.low_space(100, 5, 10), Some(5));
        first.keep();
        // the next run: the disk was there before, the stick was not, the warning is given
        let mut next = Memory::open(&dir);
        next.look(&[], &mounts(&[("nvme0-2048", false), ("usb0-0", true)]));
        assert!(next.removable);
        assert!(next.present.plugged("kern:usb0-0"));
        assert!(!next.present.plugged("kern:nvme0-2048"));
        assert_eq!(next.jobs.low_space(100, 4, 10), None, "warned once");
        // it crashes: the run after it knows nothing and looks for itself
        drop(next);
        let mut anew = Memory::open(&dir);
        anew.look(&[], &mounts(&[("usb0-0", false)]));
        assert!(anew.removable, "a stick that is only read can be pulled too");
        assert!(!anew.present.plugged("kern:usb0-0"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
