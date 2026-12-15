//! The 16 steps of the installation (DESKTOP-SPEC §6) and their order; the state machine that
//! walks them is [`crate::wizard::Wizard`].

/// The steps, numbered as on the boards.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum Step {
    /// 1 Language.
    #[default]
    Language = 1,
    /// 2 Accessibility.
    Access,
    /// 3 Keyboard.
    Keyboard,
    /// 4 Network.
    Network,
    /// 5 Try or install.
    TryOrInstall,
    /// 6 Kind of installation (desktop or server).
    Kind,
    /// 7 Hardware and drivers.
    Drivers,
    /// 8 Components.
    Components,
    /// 9 Extras.
    Extras,
    /// 10 Disk (shown together with 11).
    Disk,
    /// 11 Encryption.
    Encryption,
    /// 12 Account.
    Account,
    /// 13 Time zone.
    TimeZone,
    /// 14 Summary.
    Summary,
    /// 15 Installation.
    Install,
    /// 16 Done.
    Done,
}

impl Step {
    /// Every step in order.
    pub const ALL: [Step; 16] = [
        Step::Language,
        Step::Access,
        Step::Keyboard,
        Step::Network,
        Step::TryOrInstall,
        Step::Kind,
        Step::Drivers,
        Step::Components,
        Step::Extras,
        Step::Disk,
        Step::Encryption,
        Step::Account,
        Step::TimeZone,
        Step::Summary,
        Step::Install,
        Step::Done,
    ];

    /// 1-based number.
    pub fn number(self) -> usize {
        self as usize
    }

    /// Catalog key of the name.
    pub fn key(self) -> String {
        format!("installer.step.{}", self.number())
    }

    /// The page this step is shown on (10 and 11 share one).
    pub fn page(self) -> Step {
        if self == Step::Encryption {
            Step::Disk
        } else {
            self
        }
    }

    pub(crate) fn next(self) -> Step {
        match self {
            Step::Disk | Step::Encryption => Step::Account,
            s => Step::ALL.get(s.number()).copied().unwrap_or(Step::Done),
        }
    }

    pub(crate) fn prev(self) -> Step {
        match self {
            Step::Account => Step::Disk,
            Step::Disk | Step::Encryption => Step::Extras,
            s => Step::ALL
                .get(s.number().saturating_sub(2))
                .copied()
                .unwrap_or(Step::Language),
        }
    }
}
