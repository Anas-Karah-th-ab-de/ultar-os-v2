//! The cell of the program that speaks.
//!
//! A service starts **its own program** once more ([`command`]); called first thing in `main`,
//! [`enter`] sees that and, still before anything was read, gives up
//!
//! * new privileges and every right of the Ultar kernel,
//! * dumps of its memory (the text would stand in them) and more memory than speaking takes,
//! * and last every system call but the few of a process that reads, computes and writes
//!   (`ultar_sys::pipe`): no file, no socket, no other process, no signal.
//!
//! Then it becomes the program. A step that fails ends it before the program starts: nothing is
//! said then, and nothing is read outside the cell. The environment is empty, the memory group is
//! the one of the service, and the child goes with it.

use std::convert::Infallible;
use std::io;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Command, ExitCode};
use ultar_sys::Resource;

/// First argument of a service's program started as the cell.
const FLAG: &str = "--speech-cell";

/// Address space of the program: it takes about 12 MiB with a text of a page.
const SPACE: u64 = 256 << 20;

/// The command that starts `program` in the cell; its arguments follow.
pub(crate) fn command(program: &Path) -> io::Result<Command> {
    let mut command = Command::new(std::env::current_exe()?);
    command.env_clear().arg(FLAG).arg(program);
    Ok(command)
}

/// For the first line of `main` of every program that speaks through this crate. `None`: it was
/// started as the service it is. Otherwise it is the cell and has become the program that speaks;
/// an answer then means that it could not: 2 no program was named, 3 a step was refused, 4 the
/// program did not start.
pub fn enter() -> Option<ExitCode> {
    let mut args = std::env::args_os().skip(1);
    if args.next()? != FLAG {
        return None;
    }
    let Some(program) = args.next() else {
        return Some(ExitCode::from(2));
    };
    let mut program = Command::new(program);
    program.args(args);
    Some(match become_it(program) {
        Err(Refused::Step) => ExitCode::from(3),
        Err(Refused::Program) => ExitCode::from(4),
    })
}

/// Why the cell did not become the program.
enum Refused {
    Step,
    Program,
}

fn become_it(mut program: Command) -> Result<Infallible, Refused> {
    confine().map_err(|_| Refused::Step)?;
    // only an error comes back
    let _ = program.exec();
    Err(Refused::Program)
}

/// Gives up everything but the two pipes (see the module documentation).
pub fn confine() -> Result<(), ultar_sys::Errno> {
    let _ = ultar_sys::set_umask(0o077);
    ultar_sys::set_no_new_privileges()?;
    // Ultar kernel only: Linux has no such rights, the call fails there and nothing changes
    let _ = ultar_sys::ultar_drop_rights(u64::MAX);
    let _ = ultar_sys::cell::kill_with_parent();
    let _ = ultar_sys::set_limit(Resource::Core, 0, 0);
    let _ = ultar_sys::set_limit(Resource::AddressSpace, SPACE, SPACE);
    ultar_sys::pipe::only()
}
