//! Installation without a screen (`ultar-install-headless`): the same [`Wizard`] the graphical
//! installer drives, fed from a spec file ([`crate::headless_spec`]) instead of clicks. Nothing
//! here writes to a disk and nothing here creates an [`EraseConfirmation`] on its own: [`confirm`]
//! walks the wizard's steps in order, fills in what the spec says, and asks the wizard for the
//! confirmation on the summary – with the erase box ticked only when the spec repeats the target's
//! name under `erase`. Every rule of the wizard (valid names, password length, disk large enough,
//! target is not the medium) therefore holds for an installation without a screen too.
//!
//! **Remote installation** (`ultar-installer-ui --auto NAME`, `docs/archiv/integration/installer-boot.md`):
//! a spec with this name on the medium's start partition makes the graphical installer install from
//! it without a screen and restart – only with `require`, so that it never erases a disk that does
//! not already carry what the spec names (e.g. the old Ultar disk beside another system).
//!
//! This is a tool for test media only (the A/B gate), no product image carries the program or a
//! spec. People install with the graphical installer, which is not touched by this module.

use crate::engine::{DiskInfo, EraseConfirmation, Plan};
pub use crate::headless_spec::{
    read_spec, scrub_password_lines, scrub_spec, Lab, Spec, SpecError, ANY_DISK, MAX_SPEC_BYTES,
};
use crate::secret::Secret;
use crate::wizard::{Step, Wizard};
use std::path::{Path, PathBuf};

/// Most disks taken from a disk directory.
pub const MAX_DISKS: usize = 32;

/// The entries of a disk directory (sorted by name), each a disk named after its entry – on the
/// Ultar kernel's installation medium `/dev/ultar/disk`, as `ultar-installer-ui --disks-dir`
/// reads it. `None` when the directory cannot be read.
pub fn disks_in(dir: &Path) -> Option<Vec<(PathBuf, String)>> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .ok()?
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|n| !n.starts_with('.'))
        .take(MAX_DISKS)
        .collect();
    names.sort();
    Some(names.into_iter().map(|n| (dir.join(&n), n)).collect())
}

/// Why the wizard did not get to a confirmed installation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeadlessError {
    /// No offered disk has the name the spec gives.
    NoSuchDisk,
    /// `erase` does not name the target: the spec does not allow erasing it.
    EraseNotConfirmed,
    /// The wizard refused to leave a step (step, catalog key of the reason).
    Blocked(Step, &'static str),
    /// The target does not hold the partition under `require`, or `disk = *` without `require`.
    Required,
    /// `disk = *`: more than one disk holds the partition under `require`.
    Ambiguous,
    /// `assistant = stick`: no signed model pack on the stick, or none that suits the machine.
    NoModel,
}

impl std::fmt::Display for HeadlessError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            HeadlessError::NoSuchDisk => write!(f, "the disk named in the spec is not offered"),
            HeadlessError::EraseNotConfirmed => write!(f, "erase does not name the target disk"),
            HeadlessError::Blocked(step, reason) => write!(f, "step {step:?} refused: {reason}"),
            HeadlessError::Required => {
                write!(f, "no offered disk holds the partition named under require")
            }
            HeadlessError::Ambiguous => {
                write!(
                    f,
                    "more than one disk holds the partition named under require"
                )
            }
            HeadlessError::NoModel => write!(
                f,
                "no signed model pack on the stick that suits this machine (installer.remote.model)"
            ),
        }
    }
}

/// Fills in what the page of `step` asks for.
fn fill(w: &mut Wizard, step: Step, spec: &Spec) -> Result<(), HeadlessError> {
    match step {
        Step::Language => w.prefs.lang = spec.lang,
        Step::Keyboard => w.prefs.keyboard = spec.keyboard,
        Step::TimeZone => w.prefs.timezone = spec.timezone,
        // the pack the wizard preselects, without voice control: nobody speaks to a test machine
        Step::Components if spec.lab.model => w.prefs.assistant.voice = false,
        Step::Components => {
            w.components
                .remove(&crate::components::Component::Assistant);
        }
        Step::Disk => w.choose_disk(target(&w.disks, spec)?),
        Step::Account => {
            w.account[0].clone_from(&spec.full_name);
            w.account[1].clone_from(&spec.user);
            if let Some(device) = &spec.device {
                w.account[2].clone_from(device);
            }
            w.account[3].clone_from(&spec.ssh_key);
            w.prefs.ssh_on = spec.ssh_on;
            w.prefs.remote_on = spec.ssh_on && spec.remote_on;
            w.prefs.auto_login = spec.lab.auto_login;
            w.secrets.password = [spec.password.clone(), spec.password.clone()];
        }
        _ => {}
    }
    Ok(())
}

/// The index of the disk the spec names: by name, or with `disk = *` the one disk that holds the
/// partition under `require`; a named disk must hold it too when `require` is given.
pub fn target(disks: &[DiskInfo], spec: &Spec) -> Result<usize, HeadlessError> {
    let holds = |d: &DiskInfo| {
        spec.require
            .as_ref()
            .is_none_or(|p| d.partitions.iter().any(|n| n == p))
    };
    if spec.disk == ANY_DISK {
        if spec.require.is_none() {
            return Err(HeadlessError::Required);
        }
        let mut found = disks.iter().enumerate().filter(|(_, d)| holds(d));
        let (index, _) = found.next().ok_or(HeadlessError::Required)?;
        if found.next().is_some() {
            return Err(HeadlessError::Ambiguous);
        }
        return Ok(index);
    }
    let index = disks
        .iter()
        .position(|d| d.name == spec.disk)
        .ok_or(HeadlessError::NoSuchDisk)?;
    if !holds(&disks[index]) {
        return Err(HeadlessError::Required);
    }
    Ok(index)
}

/// Walks the wizard from its first step to the summary and confirms the installation there:
/// the plan to write and the confirmation for exactly its target. `report` hears every step
/// before it is left. Reads the disks, writes nothing.
pub fn confirm(
    spec: &Spec,
    source: PathBuf,
    disks: Vec<DiskInfo>,
    report: &mut dyn FnMut(Step),
) -> Result<(EraseConfirmation, Plan), HeadlessError> {
    walk(Wizard::new(source, disks), spec, report)
}

/// [`confirm`] with a wizard that knows the disks and the packs on the stick already.
pub fn walk(
    mut w: Wizard,
    spec: &Spec,
    report: &mut dyn FnMut(Step),
) -> Result<(EraseConfirmation, Plan), HeadlessError> {
    if spec.erase != spec.disk {
        return Err(HeadlessError::EraseNotConfirmed);
    }
    if spec.lab.model && w.prefs.assistant.choice().is_none() {
        return Err(HeadlessError::NoModel);
    }
    // the headless installer builds test images and the developer machine (make-vmware.sh): plain
    // data, as before; the graphical installer always encrypts (VS-1, docs/archiv/integration/installer-boot.md)
    w.encryption = crate::wizard::Encryption::None;
    if spec.lab.encrypt {
        let pin = std::str::from_utf8(ultar_slots::seal::LAB_PIN).unwrap_or_default();
        w.encryption = crate::wizard::Encryption::Tpm;
        w.secrets.passphrase = [Secret::new(pin), Secret::new(pin)];
    }
    while w.step != Step::Summary {
        let step = w.step;
        fill(&mut w, step, spec)?;
        report(step);
        w.advance()
            .map_err(|reason| HeadlessError::Blocked(step, reason))?;
    }
    report(Step::Summary);
    // the erase box of the summary: ticked because the spec names this very disk under `erase`
    w.erase_confirmed = true;
    w.confirm_install()
        .map_err(|reason| HeadlessError::Blocked(Step::Summary, reason))
}

/// Reads every offered disk and says one line for each: size and partition names, or why it cannot be
/// read (such a disk is not a target).
pub fn offered(disks: &[(PathBuf, String)], say: &mut dyn FnMut(String)) -> Vec<DiskInfo> {
    let mut found = Vec::new();
    for (path, name) in disks {
        match crate::engine::inspect(path, name) {
            Ok(d) => {
                say(format!(
                    "disk {name}: {} MiB, partitions {:?}",
                    d.bytes >> 20,
                    d.partitions
                ));
                found.push(d);
            }
            Err(e) => say(format!("disk {name}: not readable: {e}")),
        }
    }
    say(format!("disks offered: {}", found.len()));
    found
}

/// Installs what `spec` says from `source` onto one of `disks` (path, name): confirms through the
/// wizard, then writes. `say` hears one line per step, per tenth written and the disks offered.
/// Returns the number of partitions written.
pub fn install(
    spec: &Spec,
    source: PathBuf,
    disks: &[(PathBuf, String)],
    say: &mut dyn FnMut(String),
) -> Result<usize, String> {
    let disks = offered(disks, say);
    let mut steps = Vec::new();
    let confirmed = confirm(spec, source, disks, &mut |step| steps.push(step));
    for step in steps {
        say(format!("step={step:?}"));
    }
    let (confirmation, plan) = confirmed.map_err(|e| e.to_string())?;
    if let Some(pack) = plan.answers.get("models_pack").filter(|_| spec.lab.model) {
        say(format!("assistant: model pack {pack} from the stick"));
    }
    say(crate::remote_log::WRITING.to_owned());
    let mut tenth = 0;
    let mut progress = |done: u64, total: u64| {
        let now = done.saturating_mul(10) / total.max(1);
        if now > tenth {
            tenth = now;
            say(format!("written {} %", now * 10));
        }
    };
    crate::engine::write::execute(&plan, &confirmation, &mut progress)
        .map_err(|e| e.to_string())?;
    Ok(ultar_slots::install::parts(&plan.layout).count())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn disk(name: &str, parts: &[&str]) -> DiskInfo {
        DiskInfo {
            path: PathBuf::from(format!("/dev/ultar/disk/{name}")),
            name: name.to_owned(),
            bytes: 1 << 40,
            partitions: parts.iter().map(|p| (*p).to_owned()).collect(),
            table: None,
        }
    }

    #[test]
    fn the_target_holds_the_required_partition_and_star_picks_the_only_one() {
        let disks = [
            disk("nvme0n1", &["", "", ""]),
            disk("nvme1n1", &["ULTAR-EFI", "ultar-data"]),
        ];
        let spec = |text: &str| {
            Spec::parse(&format!("user = anas\npassword = 24680135792\n{text}")).unwrap()
        };
        let star = spec("disk = *\nerase = *\nrequire = ultar-data\n");
        assert_eq!(target(&disks, &star), Ok(1));
        // named: only when it holds the partition
        assert_eq!(
            target(
                &disks,
                &spec("disk = nvme1n1\nerase = nvme1n1\nrequire = ultar-data\n")
            ),
            Ok(1)
        );
        assert_eq!(
            target(
                &disks,
                &spec("disk = nvme0n1\nerase = nvme0n1\nrequire = ultar-data\n")
            ),
            Err(HeadlessError::Required)
        );
        // `*` never without `require`, never with two candidates, never with none
        assert_eq!(
            target(&disks, &spec("disk = *\nerase = *\n")),
            Err(HeadlessError::Required)
        );
        let two = [disk("a", &["ultar-data"]), disk("b", &["ultar-data"])];
        assert_eq!(target(&two, &star), Err(HeadlessError::Ambiguous));
        assert_eq!(target(&disks[..1], &star), Err(HeadlessError::Required));
        // without `require` a named disk is taken as before
        assert_eq!(
            target(&disks, &spec("disk = nvme0n1\nerase = nvme0n1\n")),
            Ok(0)
        );
    }
}
