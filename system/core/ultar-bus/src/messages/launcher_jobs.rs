//! Computing jobs of the device mesh, each in a short-lived cell of its own (part of the
//! launcher's contract, see [`super::launcher`]).
//!
//! The mesh lends this device's computing power to a paired device the person allowed.
//! Such a job is a program of the device's jobs folder with the other device's arguments:
//! foreign input. The launcher runs it like an app it does not trust – a cell with no
//! network, none of the person's areas, no socket of the system, its own memory group and
//! a time limit – and answers when the cell is gone. The limits and the folder are the
//! launcher's (`[jobs]` of its configuration); a caller names a program and its arguments
//! and nothing else.
//!
//! `job_run` and `job_stop` are for the mesh: the launcher asks for [`JOBS_METHOD`] as
//! well, so one policy line that names a call by mistake does not make its caller one
//! who runs jobs (`launcher.*`, the administrator's pattern, includes it).

use super::launcher::SERVICE;
use crate::message::{Call, Message};
use serde::{Deserialize, Serialize};

/// Pseudo method a caller of `job_run` and `job_stop` must hold besides the call itself.
pub const JOBS_METHOD: &str = "jobs";
/// Longest name of a job's program.
pub const MAX_JOB_PROGRAM: usize = 64;
/// Most arguments of a job.
pub const MAX_JOB_ARGS: usize = 64;
/// Longest argument of a job (bytes).
pub const MAX_JOB_ARG: usize = 4096;
/// Most output of a job that is kept (bytes); what it prints beyond is dropped.
pub const MAX_JOB_OUTPUT: usize = 16 * 1024;
/// Longest time limit a launcher gives a job (seconds), whatever its configuration says.
pub const MAX_JOB_SECONDS: u64 = 600;
/// How long a caller waits for the answer of `job_run`: the longest job and the time the
/// launcher takes to build and to end its cell.
pub const JOB_CALL_SECONDS: u64 = MAX_JOB_SECONDS + 30;

/// Whether `name` can be a job's program: a bare file name (letters, digits, `-`, `_`,
/// `.`), not hidden, at most [`MAX_JOB_PROGRAM`] bytes – never a path.
pub fn job_program_ok(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_JOB_PROGRAM
        && !name.starts_with('.')
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b'.')
}

/// Whether `args` can be a job's arguments: at most [`MAX_JOB_ARGS`], each at most
/// [`MAX_JOB_ARG`] bytes and without a NUL.
pub fn job_args_ok(args: &[String]) -> bool {
    args.len() <= MAX_JOB_ARGS
        && args
            .iter()
            .all(|a| a.len() <= MAX_JOB_ARG && !a.contains('\0'))
}

/// `launcher.job_run`: runs `program` of the jobs folder with `args` in a fresh cell and
/// answers when the cell is gone. An error means the job did **not** run (no cell could be
/// built, no free place, unknown program): it is never run without a cell instead.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct JobRun {
    /// The caller's number for this job, unique among its running jobs (for `job_stop`).
    pub job: u64,
    /// The program: a bare name inside the launcher's jobs folder.
    pub program: String,
    /// Its arguments.
    pub args: Vec<String>,
}

/// How a job's cell ended.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum JobEnd {
    /// The program ended by itself (`code`).
    Exited,
    /// The program was ended by the kernel (a signal; also: over its memory limit).
    Killed,
    /// The time limit passed; the cell was ended.
    TimedOut,
    /// The caller asked for its end (`job_stop`), or the launcher is shutting down.
    Stopped,
}

impl JobEnd {
    /// Stable lower-case word.
    pub const fn word(self) -> &'static str {
        match self {
            Self::Exited => "exited",
            Self::Killed => "killed",
            Self::TimedOut => "timed-out",
            Self::Stopped => "stopped",
        }
    }
}

/// Reply to [`JobRun`]: the cell is gone, with everything in it.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct JobRunReply {
    /// How it ended.
    pub end: JobEnd,
    /// The exit code of a program that ended by itself.
    pub code: Option<i32>,
    /// What it wrote to its standard output, line by line (at most [`MAX_JOB_OUTPUT`]).
    pub output: String,
}

/// `launcher.job_stop`: ends the cell of the caller's job `job` at once (whoever asked
/// for the job is gone). The answer of its `job_run` follows with [`JobEnd::Stopped`].
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct JobStop {
    /// The number the caller gave in [`JobRun`].
    pub job: u64,
}

/// Reply to [`JobStop`].
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct JobStopReply {
    /// `false`: the caller has no such job (it ended meanwhile).
    pub stopped: bool,
}

impl Message for JobRun {
    const VERSION: u16 = 1;
}
impl Message for JobRunReply {
    const VERSION: u16 = 1;
}
impl Message for JobStop {
    const VERSION: u16 = 1;
}
impl Message for JobStopReply {
    const VERSION: u16 = 1;
}

impl Call for JobRun {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "job_run";
    type Reply = JobRunReply;
}

impl Call for JobStop {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "job_stop";
    type Reply = JobStopReply;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_is_a_bare_name_and_arguments_are_bounded() {
        for good in ["square", "render-1", "a_b.sh", "X9"] {
            assert!(job_program_ok(good), "{good}");
        }
        let long = "a".repeat(MAX_JOB_PROGRAM + 1);
        for bad in [
            "", ".hidden", "..", "a/b", "/bin/sh", "a b", "a\n", "ä", &long,
        ] {
            assert!(!job_program_ok(bad), "{bad}");
        }
        assert!(job_args_ok(&[]));
        assert!(job_args_ok(&vec!["x".repeat(MAX_JOB_ARG); MAX_JOB_ARGS]));
        assert!(!job_args_ok(&vec![String::new(); MAX_JOB_ARGS + 1]));
        assert!(!job_args_ok(&["x".repeat(MAX_JOB_ARG + 1)]));
        assert!(!job_args_ok(&["a\0b".to_owned()]));
    }

    #[test]
    fn the_calls_belong_to_the_launcher_and_the_caller_outwaits_the_longest_job() {
        assert_eq!(JobRun::SERVICE, "launcher");
        assert_eq!(JobRun::METHOD, "job_run");
        assert_eq!(JobStop::METHOD, "job_stop");
        const { assert!(JOB_CALL_SECONDS > MAX_JOB_SECONDS) };
        let words = [
            JobEnd::Exited,
            JobEnd::Killed,
            JobEnd::TimedOut,
            JobEnd::Stopped,
        ];
        let mut seen: Vec<&str> = words.iter().map(|e| e.word()).collect();
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(seen.len(), words.len());
    }
}
