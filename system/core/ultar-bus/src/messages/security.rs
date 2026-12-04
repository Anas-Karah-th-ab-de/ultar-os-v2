//! Contract of the security state (UI plan §3.3, rule R8 "a security sign never lies"): the
//! facts only the system can prove, and the overview Settings, the shell's shield and the
//! lock screen build from them. A check that no service proves stays *unknown*: never a
//! green mark, never "encrypted".
//!
//! | Name | Kind | Retained | Owner |
//! |---|---|---|---|
//! | `security.state` | topic | yes | `ultar-init` (what the start of this boot proved) |

use crate::message::{Message, Topic};
use serde::{Deserialize, Serialize};

/// `security.state` – what the start of this boot proved (retained). `None`: not proven
/// (the check did not run or is not built yet); `Some(false)`: proven absent or failed.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct SecurityFacts {
    /// The data partition is a LUKS2 volume and was opened at start.
    pub encrypted: Option<bool>,
    /// The start chain (stage 0, verity root of the system slot) was checked.
    pub boot_verified: Option<bool>,
    /// The kernel's barrier is up with every port closed.
    pub firewall: Option<bool>,
}

impl Message for SecurityFacts {
    const VERSION: u16 = 1;
}

impl Topic for SecurityFacts {
    const TOPIC: &'static str = "security.state";
    const RETAINED: bool = true;
}

/// What the updater reports, as the overview needs it (the shell and Settings map the
/// updater's phase onto it).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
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
}

/// Everything the overview is built from.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct SecurityInputs {
    /// `security.state`, if reported.
    pub facts: Option<SecurityFacts>,
    /// `privacy.allow_unsigned_packages`, if known.
    pub unsigned_allowed: Option<bool>,
    /// The updater's state, if reported.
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
    let updates = match inputs.update {
        Some(UpdateHint::Current) => Verdict::Proven,
        Some(_) => Verdict::Task(Task::OpenUpdates),
        None => Verdict::Unknown,
    };
    let unsigned = match inputs.unsigned_allowed {
        Some(false) => Verdict::Proven,
        Some(true) => Verdict::Task(Task::ForbidUnsigned),
        None => Verdict::Unknown,
    };
    [
        (Check::Updates, updates),
        (Check::BootChain, fact(facts.boot_verified)),
        (Check::Encryption, fact(facts.encrypted)),
        (Check::Firewall, fact(facts.firewall)),
        (Check::UnsignedPackages, unsigned),
    ]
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
            boot_verified: None,
            firewall: Some(true),
        };
        assert!(!lock_line(Some(&half)), "the boot chain is not proven");
        let both = SecurityFacts {
            boot_verified: Some(true),
            ..half
        };
        assert!(lock_line(Some(&both)));
        assert_eq!(
            decode::<SecurityFacts>(&encode(&both).unwrap()).unwrap(),
            both
        );
        assert_eq!(SecurityFacts::TOPIC, "security.state");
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
}
