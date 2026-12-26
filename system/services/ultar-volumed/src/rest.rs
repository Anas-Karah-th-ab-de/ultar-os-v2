//! The service runs only while a drive that can be pulled out is there, and for a moment after
//! a call, a drive that is put in, a person who signs in, or its timer (OFFEN-PLAN 3.6; `wake`
//! and `idle_stop` of its service file). What the next run must still know is kept in a folder
//! that ends with the system (`--run-dir`): which drives were there when nobody had put one in
//! yet – else a stick that wakes the service would count as one that was always there, and get
//! no notice –, that the warning about the full disk was given, and who was in front.

use crate::jobs::Jobs;
use crate::places::{drive_of, Places};
use crate::present::Present;
use crate::service::VolumeService;
use crate::state::kern_id;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use ultar_hal_linux::block::Volume;
use ultar_svckit::store;

/// What one run of the service leaves to the next.
#[derive(Default)]
pub(crate) struct Memory {
    /// The drives that were already there at the first look.
    pub present: Present,
    /// The periodic work.
    pub jobs: Jobs,
    /// The disks whose tables were looked through for a change that a power cut interrupted:
    /// not again at every start of the service, a disk that sleeps would wake up for it.
    pub disks: BTreeSet<String>,
    /// What the kernel's places are (found out anew by every run).
    pub places: Places,
    /// The labels of the encrypted drives that are open, by their place: read when they were
    /// opened ([`crate::crypt`]), nobody can later.
    pub labels: BTreeMap<String, String>,
    /// Who was in front when somebody was last told to be, or nobody (OFFEN-PLAN 1.6).
    pub person: Option<String>,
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
        let (present, jobs, disks, person, labels) = store::load(&file).unwrap_or_default();
        let _ = std::fs::remove_file(&file);
        Self {
            present,
            jobs,
            disks,
            places: Places::default(),
            labels,
            person,
            removable: false,
            file: Some(file),
        }
    }

    /// Keeps it for the next run. Not written: a stick put in then gets no notice.
    pub fn keep(&self) {
        if let Some(file) = &self.file {
            let (present, jobs, disks) = (&self.present, &self.jobs, &self.disks);
            let kept = (present, jobs, disks, &self.person, &self.labels);
            let _ = store::save(file, &kept);
        }
    }
}

impl VolumeService {
    /// One look: the partitions this service mounts (`own`), the drives the kernel mounted
    /// itself, and the encrypted ones, open or closed.
    pub(crate) fn look(&mut self, own: &[Volume], kernel: &[(String, bool)]) {
        let disks = self.drives.kernel_disks();
        let mut names: Vec<String> = kernel.iter().map(|(name, _)| name.clone()).collect();
        self.memory.places.look(&self.drives, &names);
        names.extend(self.encrypted_names().map(str::to_owned));
        let ids = own.iter().map(|v| v.device.clone());
        let ids: Vec<String> = ids.chain(names.iter().map(|name| kern_id(name))).collect();
        let asked = &mut self.ejected.crypt;
        asked.pulled |= asked.asking.as_ref().is_some_and(|id| !ids.contains(id));
        self.memory.present.look(ids.into_iter());
        // (what it is says the disk: a partition made on a built-in one is written too)
        let pulled = |name: &String| !drive_of(&disks, name).1;
        self.memory.removable = own.iter().any(|v| !v.fixed) || names.iter().any(pulled);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mounts(list: &[(&str, bool)]) -> Vec<(String, bool)> {
        list.iter().map(|(n, rw)| ((*n).to_owned(), *rw)).collect()
    }

    /// One run of the service on a root without a word about its disks (an older kernel).
    fn run(dir: &Path, list: &[(&str, bool)]) -> VolumeService {
        let service = VolumeService::new(dir.join("root"), dir.join("media"));
        let mut service = service.with_run_dir(dir);
        service.look(&[], &mounts(list));
        service
    }

    #[test]
    fn the_stick_that_wakes_the_service_is_put_in_and_not_always_there() {
        let dir = std::env::temp_dir().join(format!("volumed-rest-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut first = run(&dir, &[("nvme0-2048", false)]).memory;
        assert!(!first.removable, "a built-in disk is never pulled out");
        assert_eq!(first.jobs.low_space(100, 5, 10), Some(5));
        first.disks.insert("nvme0".to_owned());
        // (opened with a password, and it stays open)
        let label = ("nvme0-4096".to_owned(), "Daten".to_owned());
        first.labels.extend([label]);
        first.keep();
        // the next run: the disk was there before, the stick was not, the warning is given
        let mut next = run(&dir, &[("nvme0-2048", false), ("usb0-0", true)]).memory;
        assert!(next.removable);
        assert!(next.present.plugged("kern:usb0-0"));
        assert!(!next.present.plugged("kern:nvme0-2048"));
        assert!(next.disks.contains("nvme0"), "looked through once");
        assert_eq!(next.labels["nvme0-4096"], "Daten");
        assert_eq!(next.jobs.low_space(100, 4, 10), None, "warned once");
        // it crashes: the run after it knows nothing and looks for itself
        drop(next);
        let anew = run(&dir, &[("usb0-0", false)]).memory;
        assert!(
            anew.removable,
            "a stick that is only read can be pulled too"
        );
        assert!(!anew.present.plugged("kern:usb0-0"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
