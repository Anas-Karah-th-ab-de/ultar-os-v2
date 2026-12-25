//! One person at a time (`docs/archiv/architecture/adr-personen.md`, OFFEN-PLAN 1.6), as the desktop's
//! shell does it: for each person who comes in front the phone's shell starts anew, with its
//! connections to the compositor and the bus – nothing one person left in it is there for the
//! next. It says whose home screen it shows (`shell.person`); the lock lifts only then.

use super::shell::{restore, ShellProgram};
use super::{Options, ProgramError};

impl ShellProgram {
    /// What this phone kept before it told people apart is the first administrator's: they find it
    /// when they come in front, nobody else does.
    fn adopt(&mut self, options: &Options) -> Result<(), ProgramError> {
        // (looked at once for every list of the accounts)
        let first = self.model.status.session.first.take();
        let Some(person) = options
            .user
            .as_deref()
            .filter(|p| first.as_deref() == Some(*p))
        else {
            return Ok(());
        };
        if crate::model::home::adopt(options.state.as_deref(), person) {
            restore(&mut self.model, self.home_file.as_deref());
            self.show()?;
        }
        Ok(())
    }

    /// Runs until `stop` says so (`None`), the compositor goes or somebody else is in front.
    fn run_for_one(
        &mut self,
        options: &Options,
        stop: &dyn Fn() -> bool,
    ) -> Result<Option<Option<String>>, ProgramError> {
        let person = &options.user;
        while !stop() {
            self.turn()?;
            for name in self.removed() {
                crate::model::home::forget(options.state.as_deref(), &name);
            }
            self.adopt(options)?;
            let front = self.model.status.session.front.as_ref();
            if let Some(front) = front.filter(|front| *front != person) {
                return Ok(Some(front.clone()));
            }
            self.tell_drawn(person);
        }
        Ok(None)
    }
}

/// Runs the phone shell, anew for every person who comes in front.
pub fn run(options: &Options, stop: &dyn Fn() -> bool) -> Result<(), ProgramError> {
    let mut own = options.clone();
    while !stop() {
        // (the shell of the person before is gone before the next one starts)
        let next = ShellProgram::start(&own)?.run_for_one(&own, stop)?;
        let Some(next) = next else {
            break;
        };
        own.user = next;
    }
    Ok(())
}
