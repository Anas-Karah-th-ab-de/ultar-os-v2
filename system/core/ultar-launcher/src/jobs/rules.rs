//! `[jobs]` of the launcher's configuration: where the programs of computing jobs are and
//! what a job's cell gets ([`super`]). No key lets a job have a network or an area.

use crate::config::ConfigError;
use crate::manifest::normalised_absolute;
use crate::store::UidRange;
use serde::Deserialize;
use std::path::PathBuf;
use std::time::Duration;
use ultar_bus::messages::launcher::MAX_JOB_SECONDS;

/// Most cells of jobs at once a configuration may ask for.
pub(crate) const MAX_CELLS: u32 = 16;

/// `[jobs]` as written.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RawJobs {
    programs: String,
    uid_first: u32,
    max_running: Option<u32>,
    memory_mb: Option<u64>,
    pids: Option<u32>,
    tmp_mb: Option<u64>,
    seconds: Option<u64>,
}

/// `[jobs]` of the configuration: where the programs are and what a job's cell gets.
/// Without the table no job runs.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Rules {
    /// The jobs folder: the programs the device's owner put there, and nothing else, run.
    pub programs: PathBuf,
    /// The users of the cells, one per place (`uid_first` and the `max_running - 1` after).
    pub uids: UidRange,
    /// `memory.max` of a cell's group.
    pub memory_bytes: u64,
    /// `pids.max` of a cell's group (and the process limit of its user).
    pub pids: u32,
    /// Size of a cell's private `/tmp`.
    pub tmp_bytes: u64,
    /// The time limit of a job.
    pub time: Duration,
}

fn bound(ok: bool, key: &'static str) -> Result<(), ConfigError> {
    if ok {
        Ok(())
    } else {
        Err(ConfigError::Bound(key))
    }
}

impl Rules {
    /// Checks the table; the users must lie outside the apps' range `apps`.
    pub(crate) fn check(raw: Option<RawJobs>, apps: UidRange) -> Result<Option<Self>, ConfigError> {
        let Some(raw) = raw else {
            return Ok(None);
        };
        if !normalised_absolute(&raw.programs) {
            return Err(ConfigError::Path("jobs.programs"));
        }
        let cells = raw.max_running.unwrap_or(2);
        let memory_mb = raw.memory_mb.unwrap_or(256);
        let pids = raw.pids.unwrap_or(32);
        let tmp_mb = raw.tmp_mb.unwrap_or(16);
        let seconds = raw.seconds.unwrap_or(60);
        bound((1..=MAX_CELLS).contains(&cells), "jobs.max_running")?;
        bound((8..=65536).contains(&memory_mb), "jobs.memory_mb")?;
        bound((4..=1024).contains(&pids), "jobs.pids")?;
        bound((1..=1024).contains(&tmp_mb), "jobs.tmp_mb")?;
        bound((1..=MAX_JOB_SECONDS).contains(&seconds), "jobs.seconds")?;
        let last = raw.uid_first.saturating_add(cells - 1);
        let apart = last < apps.first || raw.uid_first > apps.last;
        if raw.uid_first == 0 || last >= 65534 || !apart {
            return Err(ConfigError::Range);
        }
        Ok(Some(Self {
            programs: PathBuf::from(raw.programs),
            uids: UidRange {
                first: raw.uid_first,
                last,
            },
            memory_bytes: memory_mb << 20,
            pids,
            tmp_bytes: tmp_mb << 20,
            time: Duration::from_secs(seconds),
        }))
    }

    /// How many jobs run at once.
    pub const fn cells(&self) -> u32 {
        self.uids.last - self.uids.first + 1
    }
}
