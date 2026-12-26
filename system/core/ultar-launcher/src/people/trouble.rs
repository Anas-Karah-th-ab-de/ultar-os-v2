//! What an exchange of persons stopped at, as the log says it: the step, the entry that did not
//! move and the error number of the system. (Until 25.12.2026 the log said `outcome=failed`
//! and nothing else; what lay in the way was found on the device by hand.)

use super::swap::Stuck;
use rustix::io::Errno;
use std::io;
use ultar_service::log::Record;

/// Where an exchange stopped.
#[derive(Debug)]
pub struct Trouble {
    /// The step: `adopt` (what lies there is given its first owner), `rights` (those a person
    /// gave the apps), `state` (the file that says whose things lie in place), `away` (the
    /// things of the person who leaves), `place` (those of the person who comes).
    step: &'static str,
    why: Stuck,
}

impl Trouble {
    /// `step` stopped because of `why`.
    pub(super) fn at(step: &'static str, why: impl Into<Stuck>) -> Self {
        let why = why.into();
        Self { step, why }
    }

    /// Says it in `record`: `step`, `folder` and `entry` (a name that is no technical one is
    /// not said), `errno` (0: the system gave none).
    pub(super) fn tell(&self, record: Record) -> Record {
        let mut record = record.word("step", self.step);
        if let Some((folder, name)) = &self.why.entry {
            record = record.word("folder", folder).id_or_invalid("entry", name);
        }
        record.count("errno", u64::from(number(&self.why.error)))
    }
}

/// The error number of `error`, or that of its kind when it carries none.
fn number(error: &io::Error) -> u32 {
    let of_kind = || match error.kind() {
        io::ErrorKind::NotFound => Errno::NOENT.raw_os_error(),
        io::ErrorKind::PermissionDenied => Errno::ACCESS.raw_os_error(),
        io::ErrorKind::AlreadyExists => Errno::EXIST.raw_os_error(),
        io::ErrorKind::DirectoryNotEmpty => Errno::NOTEMPTY.raw_os_error(),
        io::ErrorKind::StorageFull => Errno::NOSPC.raw_os_error(),
        io::ErrorKind::ReadOnlyFilesystem => Errno::ROFS.raw_os_error(),
        _ => 0,
    };
    let number = error.raw_os_error().unwrap_or_else(of_kind);
    u32::try_from(number).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_service::log::{Level, ShortId, Value};

    fn said(trouble: &Trouble) -> Vec<(&'static str, Value)> {
        let record = Record::new(Level::Error, "launcher.person_front");
        trouble.tell(record).fields().to_vec()
    }

    #[test]
    fn the_entry_that_did_not_move_is_named_with_the_number() {
        let why = |name: &str| Stuck {
            entry: Some(("appdata", name.to_owned())),
            error: Errno::XDEV.into(),
        };
        let step = ("step", Value::Word("away"));
        let folder = ("folder", Value::Word("appdata"));
        let entry = Value::Id(ShortId::new("office-suite").unwrap());
        let errno = ("errno", Value::Count(18));
        let told = said(&Trouble::at("away", why("office-suite")));
        assert_eq!(told, [step, folder, ("entry", entry), errno]);
        // a name somebody gave is theirs
        let told = said(&Trouble::at("away", why("Letter to Leila")));
        assert_eq!(
            told,
            [step, folder, ("entry", Value::Word("invalid")), errno]
        );
    }

    #[test]
    fn what_is_about_no_entry_says_the_step_and_the_number_of_its_kind() {
        let told = |error: io::Error| said(&Trouble::at("state", error));
        let step = ("step", Value::Word("state"));
        let refused = told(io::ErrorKind::PermissionDenied.into());
        assert_eq!(refused, [step, ("errno", Value::Count(13))]);
        let damaged = told(io::ErrorKind::InvalidData.into());
        assert_eq!(damaged, [step, ("errno", Value::Count(0))]);
    }
}
