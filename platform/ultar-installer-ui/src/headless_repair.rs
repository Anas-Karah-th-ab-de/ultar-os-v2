//! Repair without a screen: the system of an installed disk written anew from the medium, the data
//! partition left alone ([`crate::engine::repair`], OFFEN-PLAN P5.7). The way for test media and the remote
//! installation until the graphical assistant offers it (board `InstallerRepair`, not released yet).
//!
//! The spec file is the one of [`crate::headless`] with other keys; the line `repair` makes it a
//! repair:
//!
//! ```text
//! disk    = nvme0n1        target, by the name it is offered under, or `*`: the one disk that holds a
//!                          complete Ultar installation (required)
//! repair  = nvme0n1        the same again: "write this disk's system anew" (required)
//! require = ultar-data     the target must hold a partition of this name now (optional)
//! ```
//!
//! Every other key is refused – above all `erase`: a file cannot ask for both.

use crate::engine::{repair, DiskInfo};
use crate::headless::{ANY_DISK, MAX_SPEC_BYTES};
use std::path::{Path, PathBuf};

/// What a repair without a screen is given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepairSpec {
    disk: String,
    require: Option<String>,
}

impl RepairSpec {
    /// `None`: no repair spec (an installation's, [`crate::headless::Spec`]); `Some(Err)`: refused as a
    /// whole, with the reason (never a value of the file).
    pub fn parse(text: &str) -> Option<Result<RepairSpec, String>> {
        let lines = || {
            text.lines()
                .enumerate()
                .map(|(i, l)| (i + 1, l.trim()))
                .filter(|(_, l)| !l.is_empty() && !l.starts_with('#'))
        };
        let is_repair = lines().any(|(_, l)| {
            l.split_once('=')
                .is_some_and(|(k, _)| k.trim() == "repair")
        });
        if !is_repair {
            return None;
        }
        if text.len() > MAX_SPEC_BYTES {
            return Some(Err(format!("spec longer than {MAX_SPEC_BYTES} bytes")));
        }
        let (mut disk, mut again, mut require) = (None, None, None);
        for (n, line) in lines() {
            let Some((key, value)) = line.split_once('=') else {
                return Some(Err(format!("line {n}: no key = value")));
            };
            let slot = match key.trim() {
                "disk" => &mut disk,
                "repair" => &mut again,
                "require" => &mut require,
                _ => return Some(Err(format!("line {n}: unknown key for a repair"))),
            };
            if slot.replace(value.trim().to_owned()).is_some() {
                return Some(Err(format!("line {n}: key given twice")));
            }
        }
        let disk = disk.filter(|d: &String| !d.is_empty());
        let Some(disk) = disk else {
            return Some(Err("disk missing".to_owned()));
        };
        if again.as_ref() != Some(&disk) {
            return Some(Err("repair does not name the target disk".to_owned()));
        }
        Some(Ok(RepairSpec {
            disk,
            require: require.filter(|r| !r.is_empty()),
        }))
    }
}

/// The disk the spec names; `*`: the only one with a complete Ultar installation.
fn target<'a>(disks: &'a [DiskInfo], spec: &RepairSpec) -> Result<&'a DiskInfo, String> {
    let fits = |d: &&DiskInfo| {
        spec.require
            .as_ref()
            .is_none_or(|p| d.partitions.iter().any(|n| n == p))
    };
    if spec.disk != ANY_DISK {
        let disk = disks
            .iter()
            .find(|d| d.name == spec.disk)
            .ok_or("the disk named in the spec is not offered")?;
        return Some(disk)
            .filter(fits)
            .ok_or_else(|| "the disk does not hold the partition named under require".to_owned());
    }
    let mut found = disks.iter().filter(|d| repair::possible(d)).filter(fits);
    match (found.next(), found.next()) {
        (Some(d), None) => Ok(d),
        (None, _) => Err("no offered disk holds a complete installation".to_owned()),
        (Some(_), Some(_)) => Err("more than one disk holds an installation".to_owned()),
    }
}

/// Repairs what `spec` says from `source` on one of `disks` (path, name). `say` hears one line per tenth
/// written. Returns the number of partitions written.
pub fn run(
    spec: &RepairSpec,
    source: &Path,
    disks: &[(PathBuf, String)],
    say: &mut dyn FnMut(String),
) -> Result<usize, String> {
    let disks: Vec<DiskInfo> = disks
        .iter()
        .filter_map(|(path, name)| crate::engine::inspect(path, name).ok())
        .collect();
    say(format!("disks offered: {}", disks.len()));
    let disk = target(&disks, spec)?;
    let plan = repair::plan(source, disk).map_err(|e| e.to_string())?;
    // the spec named the disk twice (`parse`): the typed confirmation of the board
    let confirm = plan
        .confirm(&disk.name, &disk.name)
        .ok_or("the disk has no name")?;
    let mut tenth = 0;
    let mut progress = |done: u64, total: u64| {
        let now = done.saturating_mul(10) / total.max(1);
        if now > tenth {
            tenth = now;
            say(format!("written {} %", now * 10));
        }
    };
    repair::execute(&plan, &confirm, &mut progress).map_err(|e| e.to_string())?;
    Ok(plan.parts.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_repair_spec_names_the_disk_twice_and_nothing_else() {
        let ok = RepairSpec::parse("# x\ndisk = *\nrepair = *\nrequire = ultar-data\n");
        assert_eq!(
            ok,
            Some(Ok(RepairSpec {
                disk: "*".into(),
                require: Some("ultar-data".into())
            }))
        );
        assert_eq!(RepairSpec::parse("disk = a\nerase = a\nuser = u\n"), None);
        for bad in [
            "disk = a\nrepair = b\n",
            "repair = a\n",
            "disk = a\nrepair = a\nerase = a\n",
            "disk = a\nrepair = a\nrepair = a\n",
            "disk =\nrepair =\n",
            "disk = a\nrepair = a\nnow\n",
        ] {
            assert!(matches!(RepairSpec::parse(bad), Some(Err(_))), "{bad:?}");
        }
    }
}
