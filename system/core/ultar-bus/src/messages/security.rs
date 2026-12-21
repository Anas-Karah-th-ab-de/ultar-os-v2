//! Contract of the security state (UI plan §3.3, rule R8 "a security sign never lies"): the
//! facts only the system can prove, and the overview Settings, the shell's shield and the
//! lock screen build from them. A check that no service proves stays *unknown*: never a
//! green mark, never "encrypted".
//!
//! | Name | Kind | Retained | Owner |
//! |---|---|---|---|
//! | `security.state` | topic | yes | `ultar-init` (what the start of this boot proved) |

use super::update::{Phase, Progress};
use crate::message::{Message, Topic};
use serde::{Deserialize, Serialize};

/// `security.state` – what the system proved (retained). `None`: not proven (the check did
/// not run, is not built yet, or its service did not report); `Some(false)`: proven absent
/// or failed. Version 2: ultar-init also folds in the updater's state and the setting for
/// unsigned packages, so the lock screen and the shield need this one topic. Version 3: and the
/// developer access's switch (`ssh.state`), which the lock screen names while it is on.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct SecurityFacts {
    /// The data partition is a LUKS2 volume and was opened at start.
    pub encrypted: Option<bool>,
    /// The start chain (stage 0, verity root of the system slot) was checked.
    pub boot_verified: Option<bool>,
    /// The kernel's barrier is up with every port closed (`net.firewall`).
    pub firewall: Option<bool>,
    /// The updater's state (`update.progress`).
    pub update: Option<UpdateHint>,
    /// `privacy.allow_unsigned_packages` as settingsd reports it.
    pub unsigned_allowed: Option<bool>,
    /// The developer access over SSH is switched on (`ssh.state` of its switch; version 3).
    pub ssh: Option<bool>,
    /// The kernel's barrier is up (refuses what is not opened), whether or not ports are open in it
    /// (`net.firewall`; version 4). With `firewall == Some(false)` it tells "up, a port is open" (the
    /// developer access, the mesh) from "not up" – before, both read "the firewall is not up" (G1
    /// 2026-12-21, HW-13 part 2).
    pub firewall_up: Option<bool>,
}

impl Message for SecurityFacts {
    const VERSION: u16 = 4;
}

impl Topic for SecurityFacts {
    const TOPIC: &'static str = "security.state";
    const RETAINED: bool = true;
}

/// What the updater reports, as the overview needs it ([`UpdateHint::of`]).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum UpdateHint {
    /// Up to date as far as the updater knows, no failure.
    Current,
    /// A newer release can be installed.
    Available,
    /// Installed; a restart starts it.
    RestartNeeded,
    /// The last update failed.
    Failed,
}

impl UpdateHint {
    /// The hint of the updater's progress; `None` while it works (checking, downloading,
    /// installing, verifying): nothing is proven then.
    pub fn of(progress: &Progress) -> Option<UpdateHint> {
        if progress.error_key.is_some() {
            return Some(UpdateHint::Failed);
        }
        match progress.phase {
            Phase::Idle => Some(UpdateHint::Current),
            Phase::RebootRequired => Some(UpdateHint::RestartNeeded),
            Phase::Available | Phase::Staged | Phase::Paused => Some(UpdateHint::Available),
            Phase::Checking | Phase::Downloading | Phase::Applying | Phase::Verifying => None,
        }
    }
}

/// One line of the security overview.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Check {
    /// Updates.
    Updates,
    /// Start chain checked.
    BootChain,
    /// Data encryption.
    Encryption,
    /// The kernel's barrier.
    Firewall,
    /// Packages without a signature (`privacy.allow_unsigned_packages`).
    UnsignedPackages,
}

/// The state of one check.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Verdict {
    /// Proven in order: the only state with a green mark.
    Proven,
    /// Something needs the person; the line offers its button.
    Task(Task),
    /// Not proven either way: no mark, no promise.
    Unknown,
}

/// What the button of a line does.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Task {
    /// Open the updates (install, restart, try again).
    OpenUpdates,
    /// Set `privacy.allow_unsigned_packages` back to `false`.
    ForbidUnsigned,
    /// Nothing the person can do here; the line says what is wrong.
    Explain,
    /// The barrier is up and refuses everything else; ports opened in it (developer access, mesh).
    PortsOpen,
}

/// Everything the overview is built from. A consumer that follows the updater or the
/// setting itself passes what it knows; what it does not know comes from the facts.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct SecurityInputs {
    /// `security.state`, if reported.
    pub facts: Option<SecurityFacts>,
    /// `privacy.allow_unsigned_packages`, if known first hand.
    pub unsigned_allowed: Option<bool>,
    /// The updater's state, if known first hand.
    pub update: Option<UpdateHint>,
}

/// The lines of the overview, in the order they are shown.
pub fn overview(inputs: &SecurityInputs) -> [(Check, Verdict); 5] {
    let fact = |f: Option<bool>| match f {
        Some(true) => Verdict::Proven,
        Some(false) => Verdict::Task(Task::Explain),
        None => Verdict::Unknown,
    };
    let facts = inputs.facts.unwrap_or_default();
    let updates = match inputs.update.or(facts.update) {
        Some(UpdateHint::Current) => Verdict::Proven,
        Some(_) => Verdict::Task(Task::OpenUpdates),
        None => Verdict::Unknown,
    };
    let unsigned = match inputs.unsigned_allowed.or(facts.unsigned_allowed) {
        Some(false) => Verdict::Proven,
        Some(true) => Verdict::Task(Task::ForbidUnsigned),
        None => Verdict::Unknown,
    };
    [
        (Check::Updates, updates),
        (Check::BootChain, fact(facts.boot_verified)),
        (Check::Encryption, fact(facts.encrypted)),
        (Check::Firewall, firewall(&facts)),
        (Check::UnsignedPackages, unsigned),
    ]
}

/// The firewall's line: every port closed, up with ports open, not up, or not reported.
fn firewall(facts: &SecurityFacts) -> Verdict {
    match (facts.firewall, facts.firewall_up) {
        (Some(true), _) => Verdict::Proven,
        (Some(false), Some(true)) => Verdict::Task(Task::PortsOpen),
        (Some(false), _) => Verdict::Task(Task::Explain),
        (None, _) => Verdict::Unknown,
    }
}

/// The shield of the bar: the dot shows when a line needs the person.
pub fn needs_attention(inputs: &SecurityInputs) -> bool {
    overview(inputs)
        .iter()
        .any(|(_, v)| matches!(v, Verdict::Task(_)))
}

/// The lock screen's line "Encrypted · start chain checked": only when both are proven.
pub fn lock_line(facts: Option<&SecurityFacts>) -> bool {
    facts.is_some_and(|f| f.encrypted == Some(true) && f.boot_verified == Some(true))
}

/// Whether the lock screen says "SSH access on" (OFFEN-PLAN 7.6): only when the switch reported
/// it on – a root shell over the network is never left unnamed while it may be open.
pub fn ssh_line(facts: Option<&SecurityFacts>) -> bool {
    facts.is_some_and(|f| f.ssh == Some(true))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::{decode, encode};

    #[test]
    fn nothing_unproven_is_green() {
        let nothing = SecurityInputs::default();
        assert!(overview(&nothing)
            .iter()
            .all(|(_, v)| *v == Verdict::Unknown));
        assert!(!needs_attention(&nothing));
        assert!(!lock_line(None));
        let half = SecurityFacts {
            encrypted: Some(true),
            firewall: Some(true),
            ..SecurityFacts::default()
        };
        assert!(!lock_line(Some(&half)), "the boot chain is not proven");
        let both = SecurityFacts {
            boot_verified: Some(true),
            ..half
        };
        assert!(lock_line(Some(&both)));
        assert!(!ssh_line(Some(&both)) && !ssh_line(None));
        assert!(ssh_line(Some(&SecurityFacts {
            ssh: Some(true),
            ..both
        })));
        assert_eq!(
            decode::<SecurityFacts>(&encode(&both).unwrap()).unwrap(),
            both
        );
        assert_eq!(SecurityFacts::TOPIC, "security.state");
    }

    #[test]
    fn a_barrier_with_open_ports_is_not_called_down() {
        let line = |firewall, firewall_up| {
            overview(&SecurityInputs {
                facts: Some(SecurityFacts {
                    firewall,
                    firewall_up,
                    ..SecurityFacts::default()
                }),
                ..SecurityInputs::default()
            })[3]
        };
        assert_eq!(
            line(Some(true), Some(true)),
            (Check::Firewall, Verdict::Proven)
        );
        // G1 2026-12-21: up, developer access open – before this said "not up"
        assert_eq!(
            line(Some(false), Some(true)),
            (Check::Firewall, Verdict::Task(Task::PortsOpen))
        );
        assert_eq!(
            line(Some(false), Some(false)),
            (Check::Firewall, Verdict::Task(Task::Explain))
        );
        assert_eq!(
            line(Some(false), None),
            (Check::Firewall, Verdict::Task(Task::Explain))
        );
        assert_eq!(line(None, None), (Check::Firewall, Verdict::Unknown));
    }

    #[test]
    fn unsigned_packages_and_updates_ask_for_the_person() {
        let allowed = SecurityInputs {
            unsigned_allowed: Some(true),
            ..SecurityInputs::default()
        };
        assert!(needs_attention(&allowed));
        assert_eq!(
            overview(&allowed)[4],
            (Check::UnsignedPackages, Verdict::Task(Task::ForbidUnsigned))
        );
        let fine = SecurityInputs {
            unsigned_allowed: Some(false),
            update: Some(UpdateHint::Current),
            facts: None,
        };
        assert!(!needs_attention(&fine));
        assert_eq!(overview(&fine)[0].1, Verdict::Proven);
        let restart = SecurityInputs {
            update: Some(UpdateHint::RestartNeeded),
            ..fine
        };
        assert_eq!(overview(&restart)[0].1, Verdict::Task(Task::OpenUpdates));
        let off = SecurityInputs {
            facts: Some(SecurityFacts {
                firewall: Some(false),
                ..SecurityFacts::default()
            }),
            ..fine
        };
        assert_eq!(overview(&off)[3].1, Verdict::Task(Task::Explain));
    }

    #[test]
    fn the_facts_fill_what_a_consumer_does_not_know_itself() {
        let facts = SecurityFacts {
            update: Some(UpdateHint::Failed),
            unsigned_allowed: Some(true),
            ..SecurityFacts::default()
        };
        let only_facts = SecurityInputs {
            facts: Some(facts),
            ..SecurityInputs::default()
        };
        assert_eq!(overview(&only_facts)[0].1, Verdict::Task(Task::OpenUpdates));
        assert_eq!(
            overview(&only_facts)[4].1,
            Verdict::Task(Task::ForbidUnsigned)
        );
        let first_hand = SecurityInputs {
            unsigned_allowed: Some(false),
            update: Some(UpdateHint::Current),
            ..only_facts
        };
        assert!(!needs_attention(&first_hand), "first hand wins");
    }

    #[test]
    fn only_a_quiet_updater_proves_anything() {
        let at = |phase, error: Option<&str>| Progress {
            phase,
            done: 0,
            total: 0,
            version: None,
            critical: false,
            notes_key: None,
            error_key: error.map(str::to_owned),
        };
        assert_eq!(
            UpdateHint::of(&at(Phase::Idle, None)),
            Some(UpdateHint::Current)
        );
        assert_eq!(
            UpdateHint::of(&at(Phase::Idle, Some("update.error.network"))),
            Some(UpdateHint::Failed)
        );
        assert_eq!(UpdateHint::of(&at(Phase::Downloading, None)), None);
        assert_eq!(
            UpdateHint::of(&at(Phase::RebootRequired, None)),
            Some(UpdateHint::RestartNeeded)
        );
        assert_eq!(
            UpdateHint::of(&at(Phase::Staged, None)),
            Some(UpdateHint::Available)
        );
    }
}
