//! Which drives were put in while the system was running: a drive that is already there at
//! the service's first look (the built-in disks, a stick left in over a restart) is not
//! "plugged" and gets no notice in the shell; one that appears later is, until it is pulled.

use std::collections::BTreeSet;
use ultar_bus::messages::volumes::DriveKind;
use ultar_hal_linux::medium::Medium;

use crate::places::Places;

/// The drives seen at the first look and still there.
#[derive(Clone, Debug, Default)]
pub(crate) struct Present {
    /// The first look happened.
    looked: bool,
    /// Ids present at the first look that were not pulled since.
    already: BTreeSet<String>,
    /// What the kernel's places are.
    pub(crate) places: Places,
}

impl Present {
    /// One look at the drives present now (`ids`: partitions and the kernel's own mounts).
    pub(crate) fn look(&mut self, ids: impl Iterator<Item = String>) {
        let now: BTreeSet<String> = ids.collect();
        if self.looked {
            // a drive pulled out and put back is plugged in
            self.already.retain(|id| now.contains(id));
        } else {
            self.already = now;
            self.looked = true;
        }
    }

    /// `id` was put in while the system was running. Before the first look nothing is.
    pub(crate) fn plugged(&self, id: &str) -> bool {
        self.looked && !self.already.contains(id)
    }
}

/// The bus's name for the kind of drive.
pub(crate) fn kind(medium: Medium) -> DriveKind {
    match medium {
        Medium::Usb => DriveKind::Usb,
        Medium::Card => DriveKind::Card,
        Medium::Fixed => DriveKind::Disk,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(list: &[&str]) -> impl Iterator<Item = String> {
        list.iter()
            .map(|s| (*s).to_owned())
            .collect::<Vec<_>>()
            .into_iter()
    }

    #[test]
    fn drives_there_at_the_start_are_not_plugged() {
        let mut p = Present::default();
        assert!(!p.plugged("sdb1"), "nothing before the first look");
        p.look(ids(&["kern:usb0-0", "sdb1"]));
        assert!(!p.plugged("kern:usb0-0") && !p.plugged("sdb1"));
        // put in while running
        p.look(ids(&["kern:usb0-0", "sdb1", "sdc1"]));
        assert!(p.plugged("sdc1"));
        // pulled and put back: plugged now
        p.look(ids(&["kern:usb0-0"]));
        p.look(ids(&["kern:usb0-0", "sdb1"]));
        assert!(p.plugged("sdb1") && !p.plugged("kern:usb0-0"));
    }

    #[test]
    fn kinds() {
        assert_eq!(kind(Medium::Usb), DriveKind::Usb);
        assert_eq!(kind(Medium::Card), DriveKind::Card);
        assert_eq!(kind(Medium::Fixed), DriveKind::Disk);
    }
}
