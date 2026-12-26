//! Repairing an installed Ultar OS from the assistant (board *InstallerRepair*, OFFEN-PLAN P5.7):
//! what the disk step asks before it, and which steps it leaves out.
//!
//! The system is written anew, the data partition and the partition table are left alone; what is
//! written where is [`crate::engine::repair`]'s. Here stand the rules of the asking: a repair is
//! offered only for a disk that holds a whole Ultar OS, and it needs the name of the disk typed as
//! it is shown. It never turns into an installation by itself, nor an installation into a repair:
//! whoever changes between the two walks through the steps behind the disk again.

use crate::engine::repair::{self, RepairConfirmation, RepairPlan};
use crate::engine::EngineError;
use crate::wizard::{DiskMode, Step, Wizard};
use ultar_bus::messages::volumes_names::disks_called;
use ultar_i18n::Translator;

/// What is asked before a repair.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RepairAsk {
    /// What would be written, or why it cannot be; `None`: no Ultar OS on the chosen disk.
    pub plan: Option<Result<RepairPlan, EngineError>>,
    /// The version of the Ultar OS on the disk, as far as its kernels tell.
    pub version: Option<u64>,
    /// What the chosen disk is called on the page.
    pub shown: String,
    /// Its name as the person typed it.
    pub typed: String,
}

impl RepairAsk {
    /// That version in words: 9014 is 0.9.14 (`tools/release/build-release.sh`).
    pub fn found(&self) -> Option<String> {
        let version = self.version?;
        let (major, rest) = (version / 1_000_000, version % 1_000_000);
        Some(format!("{major}.{}.{}", rest / 1000, rest % 1000))
    }

    /// The confirmation, once the name is typed as it is shown (capitals and spaces around it do
    /// not count).
    fn confirmed(&self) -> Option<RepairConfirmation> {
        let Some(Ok(plan)) = &self.plan else {
            return None;
        };
        let same = |name: &str| name.trim().to_lowercase();
        plan.confirm(&same(&self.shown), &same(&self.typed))
    }
}

impl Wizard {
    /// Whether the chosen disk is repaired instead of installed on.
    pub fn repairs(&self) -> bool {
        self.layout.mode == DiskMode::Repair
    }

    /// Whether there is a whole Ultar OS on the chosen disk.
    pub fn finds_ultar(&self) -> bool {
        self.layout.repair.plan.is_some()
    }

    /// The ways of using the chosen disk, in the order they are offered.
    pub fn modes(&self) -> &'static [DiskMode] {
        match self.finds_ultar() {
            true => &[DiskMode::Repair, DiskMode::Whole, DiskMode::Manual],
            false => &[DiskMode::Whole, DiskMode::Beside, DiskMode::Manual],
        }
    }

    /// Looks for an Ultar OS on the chosen disk (only reads). A disk without one is not repaired.
    pub(crate) fn look_for_ultar(&mut self) {
        let disk = self.disk.and_then(|i| self.disks.get(i));
        let disk = disk.filter(|disk| repair::possible(disk));
        self.layout.repair = RepairAsk {
            plan: disk.map(|d| repair::plan(&self.machine.source, d, self.machine.floor)),
            version: disk.and_then(repair::version_on),
            ..RepairAsk::default()
        };
        if self.repairs() && !self.finds_ultar() {
            self.set_mode(DiskMode::Whole);
        }
    }

    /// Chooses disk `index` for a person at the screen: where Ultar OS is on it already, its repair
    /// is chosen first, because it is the way that loses nothing.
    pub fn offer_disk(&mut self, index: usize) {
        self.choose_disk(index);
        if self.finds_ultar() {
            self.set_mode(DiskMode::Repair);
        }
    }

    /// Another way of using the disk. Between a repair and an installation the steps behind the
    /// disk are open again: an installation needs an account, and the one of a repair stays.
    pub fn set_mode(&mut self, mode: DiskMode) {
        let was = self.repairs();
        self.layout.mode = mode;
        if was != self.repairs() {
            self.editing = false;
            self.reached = self.reached.min(Step::Disk);
        }
        self.replan();
    }

    /// Notes what the chosen disk is called in the language of `tr`.
    pub(crate) fn name_disk(&mut self, tr: &Translator) {
        let names: Vec<&str> = self.disks.iter().map(|d| d.name.as_str()).collect();
        let called = self
            .disk
            .and_then(|i| disks_called(&names, tr).into_iter().nth(i));
        self.layout.repair.shown = called.unwrap_or_default();
    }

    /// Whether `step` is left out: a repair asks for no encryption, account and time zone, they
    /// stay as they are on the disk.
    pub fn skips(&self, step: Step) -> bool {
        self.repairs() && matches!(step, Step::Encryption | Step::Account | Step::TimeZone)
    }

    /// The step behind the shown one.
    pub(crate) fn after(&self) -> Step {
        match self.step {
            Step::Disk | Step::Encryption if self.repairs() => Step::Summary,
            step => step.next(),
        }
    }

    /// The step before the shown one.
    pub(crate) fn before(&self) -> Step {
        match self.step {
            Step::Summary if self.repairs() => Step::Disk,
            step => step.prev(),
        }
    }

    /// Why the repair cannot go on (`None`: it can).
    pub(crate) fn repair_blocked(&self) -> Option<&'static str> {
        match &self.layout.repair.plan {
            None => Some("installer.reason.disk"),
            Some(Err(EngineError::TooSmall(..))) => Some("installer.reason.space"),
            Some(Err(EngineError::TargetIsSource)) => Some("installer.reason.source"),
            Some(Err(e @ (EngineError::Older(..) | EngineError::Repair(_)))) => Some(e.key()),
            Some(Err(_)) => Some("installer.reason.medium"),
            Some(Ok(_)) if self.layout.repair.confirmed().is_none() => {
                Some("installer.reason.repair_name")
            }
            Some(Ok(_)) => None,
        }
    }

    /// The Repair button on the summary: the confirmation for exactly the chosen disk, only with
    /// its name typed. Moves to step 15.
    pub fn confirm_repair(&mut self) -> Result<(RepairConfirmation, RepairPlan), &'static str> {
        if self.step != Step::Summary || !self.repairs() {
            return Err("installer.reason.not_summary");
        }
        if let Some(reason) = self.repair_blocked() {
            return Err(reason);
        }
        let ask = &self.layout.repair;
        let (Some(confirmation), Some(Ok(plan))) = (ask.confirmed(), ask.plan.clone()) else {
            return Err("installer.reason.disk");
        };
        self.step = Step::Install;
        self.reached = Step::Install;
        Ok((confirmation, plan))
    }
}
