//! Where a computing job of another device runs: in a short-lived cell the launcher builds
//! for it (`launcher.job_run`, `docs/archiv/integration/ultar-mesh.md` "Jobs in a cell") – or
//! nowhere.
//!
//! The mesh itself never executes a program for another device. It names the program
//! (a bare name of the jobs folder) and the arguments; the launcher builds the cell – no
//! network, nothing of the person, its own user, memory group and time limit – runs the
//! job there and answers when the cell is gone. Every answer that is not a result means
//! "it did not run": the job is refused to the device that asked ([`NoCell`]).

use std::time::Duration;
use ultar_bus::messages::launcher::{JobEnd, JobRun, JobRunReply, JobStop, JOB_CALL_SECONDS};
use ultar_bus::Client;

/// How long the launcher gets to take the request to end a cell.
const STOP_TIME: Duration = Duration::from_secs(5);

/// No cell could be built for the job: it did not run.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct NoCell;

/// How a job ended in its cell: its exit code (`None`: it was ended from outside – a
/// limit, a signal, a stop) and what it printed.
pub type Ran = (Option<i32>, String);

/// The cells for the jobs of other devices.
pub trait JobCell: Send + Sync {
    /// Runs `program` (a bare name of the jobs folder) with `args` in a fresh cell and
    /// waits until the cell is gone. `token` names the job for [`JobCell::stop`].
    fn run(&self, token: u64, program: &str, args: &[String]) -> Result<Ran, NoCell>;

    /// Ends the cell of the job `token` at once: the device that asked for it is gone.
    fn stop(&self, token: u64);
}

/// What the device that asked gets of the launcher's answer: an exit code only from a
/// program that ended by itself.
pub fn ran(reply: JobRunReply) -> Ran {
    let code = reply.code.filter(|_| reply.end == JobEnd::Exited);
    (code, reply.output)
}

/// The launcher's cells, asked for over the bus.
pub struct LauncherCell(Client);

impl LauncherCell {
    /// Cells of the launcher reached through `client`.
    pub fn new(client: Client) -> Self {
        Self(client)
    }
}

impl JobCell for LauncherCell {
    fn run(&self, token: u64, program: &str, args: &[String]) -> Result<Ran, NoCell> {
        let call = JobRun {
            job: token,
            program: program.to_owned(),
            args: args.to_vec(),
        };
        // any error – no launcher, no cell, no free place, not allowed – is "did not run"
        self.0
            .call(&call, Duration::from_secs(JOB_CALL_SECONDS))
            .map(ran)
            .map_err(|_| NoCell)
    }

    fn stop(&self, token: u64) {
        let _ = self.0.call(&JobStop { job: token }, STOP_TIME);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_program_that_ended_by_itself_has_an_exit_code() {
        let reply = |end, code| JobRunReply {
            end,
            code,
            output: "out".into(),
        };
        assert_eq!(ran(reply(JobEnd::Exited, Some(3))), (Some(3), "out".into()));
        for end in [JobEnd::Killed, JobEnd::TimedOut, JobEnd::Stopped] {
            assert_eq!(ran(reply(end, Some(0))), (None, "out".into()), "{end:?}");
        }
    }
}
