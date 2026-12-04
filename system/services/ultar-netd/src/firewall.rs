//! The kernel's barrier as `net.firewall` (retained): read from `/proc/ultar/firewall` (only a
//! service with the right `net_admin` may read it – this one), reported when it changed.
//! ultar-init folds it into `security.state`; a kernel without the file reports nothing.

use std::path::{Path, PathBuf};
use ultar_bus::messages::firewall::FirewallState;

/// Where the kernel reports its barrier, below the service's root.
pub const FILE: &str = "proc/ultar/firewall";

/// The barrier as last reported.
pub struct Barrier {
    file: PathBuf,
    last: Option<FirewallState>,
}

impl Barrier {
    /// The barrier of the kernel below `root`.
    pub fn new(root: &Path) -> Self {
        Self {
            file: root.join(FILE),
            last: None,
        }
    }

    /// The barrier now; `None` when the kernel does not report one.
    pub fn read(&self) -> Option<FirewallState> {
        FirewallState::parse(&std::fs::read_to_string(&self.file).ok()?)
    }

    /// The barrier when it changed since the last report.
    pub fn changed(&mut self) -> Option<FirewallState> {
        let now = self.read()?;
        (self.last != Some(now)).then(|| {
            self.last = Some(now);
            now
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_barrier_is_reported_once_per_change_and_never_made_up() {
        let root = std::env::temp_dir().join(format!("netd-fw-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let mut barrier = Barrier::new(&root);
        assert_eq!(barrier.changed(), None, "no kernel file: nothing claimed");
        std::fs::create_dir_all(root.join("proc/ultar")).unwrap();
        std::fs::write(root.join(FILE), "standard: alles zu\nping aus\n").unwrap();
        let closed = barrier.changed().unwrap();
        assert!(closed.closed());
        assert_eq!(barrier.changed(), None, "unchanged");
        std::fs::write(root.join(FILE), "standard: alles zu\noffen tcp 22\n").unwrap();
        assert!(!barrier.changed().unwrap().closed());
        let _ = std::fs::remove_dir_all(&root);
    }
}
