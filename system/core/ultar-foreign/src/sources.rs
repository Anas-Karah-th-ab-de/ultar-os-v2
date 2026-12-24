//! What comes from the Linux area's own signed sources (Ubuntu's archive, `/etc/apt`): a package
//! by its name, what a `.deb` of the person needs, and the updates of an area that holds programs
//! of the person (`docs/archiv/integration/ultar-foreign.md`, "The area's sources").
//!
//! The network and the code of a package never meet:
//!
//! 1. **load** – `apt-get update` and `apt-get --download-only …` in the installation cell **with**
//!    the kernel's barrier "internet only" ([`CellJob::net`]): apt fetches and checks the signatures
//!    of the lists; no package is unpacked, no script of one runs.
//! 2. **install** – `apt-get …` in the installation cell **without** any network: here the packages'
//!    scripts run, from what apt has checked and kept in its cache.
//!
//! A kernel without the barrier (Linux) builds no cell with a network: [`Failure::Network`].

use crate::cellrun::{self, CellJob, Mode, SetupStep};
use crate::jobs::Ctx;
use std::path::{Path, PathBuf};
use std::time::Duration;
use ultar_bus::messages::foreign::Failure;

/// Longest wait for one run of the package manager.
const LIMIT: Duration = Duration::from_secs(30 * 60);
/// Longest wait for a question to the package database.
const ASK_LIMIT: Duration = Duration::from_secs(120);

/// Options of every run: the cell is apt's sandbox (no switch to `_apt`: no set-id in the cell).
const ALWAYS: [&str; 5] = [
    "/usr/bin/apt-get",
    "-o",
    "APT::Sandbox::User=root",
    "-y",
    "--no-install-recommends",
];
/// Options of the runs with the network: a list that did not arrive is an error, not a remark
/// (apt would go on with the old lists), and a dead line ends.
const LOADING: [&str; 6] = [
    "-o",
    "APT::Update::Error-Mode=any",
    "-o",
    "Acquire::Retries=2",
    "-o",
    "Acquire::http::Timeout=30",
];

/// How a run of the package manager ended.
struct Ran {
    good: bool,
    /// The cell with a network could not be built (no barrier).
    no_net: bool,
    output: String,
}

fn command(net: bool, args: &[&str]) -> Vec<String> {
    let loading: &[&str] = if net { &LOADING } else { &[] };
    [&ALWAYS[..], loading, args]
        .concat()
        .into_iter()
        .map(str::to_owned)
        .collect()
}

/// The area's package manager in the installation cell; `helper` is the service's program.
#[derive(Clone, Copy, Debug)]
pub struct Apt<'a> {
    /// The service's program (the cells' helper).
    pub helper: &'a Path,
    /// The Linux area.
    pub area: &'a Path,
    /// Shown read-only at `/run/inbox`.
    pub inbox: Option<&'a Path>,
}

impl<'a> Apt<'a> {
    /// The area of the service, with `inbox`.
    pub fn of(ctx: &'a Ctx, area: &'a Path, inbox: Option<&'a Path>) -> Self {
        Self {
            helper: &ctx.helper,
            area,
            inbox,
        }
    }

    fn cell(&self, mode: Mode, net: bool, program: Vec<String>, limit: Duration) -> Option<Ran> {
        let job = CellJob {
            mode,
            runtime: self.area.to_owned(),
            inbox: self.inbox.map(PathBuf::from),
            net,
            program,
        };
        let ran = cellrun::run(self.helper, &job, limit).ok()?;
        let guard = SetupStep::NetGuard;
        Some(Ran {
            good: ran.code == Some(0),
            no_net: ran.code.and_then(SetupStep::of_code) == Some(guard),
            output: String::from_utf8_lossy(&ran.output).into_owned(),
        })
    }

    fn run(&self, net: bool, args: &[&str]) -> Result<Ran, Failure> {
        let ran = self.cell(Mode::Install, net, command(net, args), LIMIT);
        let ran = ran.ok_or(Failure::Internal)?;
        if !ran.good {
            say(args, &ran);
        }
        Ok(ran)
    }

    /// One run without the network that must succeed.
    pub fn offline(&self, args: &[&str]) -> Result<(), Failure> {
        let ran = self.run(false, args)?;
        ran.good.then_some(()).ok_or(Failure::Refused)
    }

    /// One run with the network; anything but success is [`Failure::Network`].
    fn online(&self, args: &[&str]) -> Result<(), Failure> {
        let ran = self.run(true, args)?;
        ran.good.then_some(()).ok_or(Failure::Network)
    }

    /// Whether a cell with the network can be built here (asked before the person is).
    pub fn has_network(&self) -> bool {
        let program = command(true, &["--version"]);
        self.cell(Mode::Install, true, program, ASK_LIMIT)
            .is_some_and(|ran| ran.good && !ran.no_net)
    }

    /// What `args` would load: `None` when the package manager cannot tell (something it needs is
    /// not in its lists), else the number of files from the network.
    fn missing(&self, args: &[&str]) -> Result<Option<usize>, Failure> {
        let words = [&["-qq", "--print-uris"], args].concat();
        let program = command(false, &words);
        let ran = self.cell(Mode::Install, false, program, LIMIT);
        let ran = ran.ok_or(Failure::Internal)?;
        Ok(ran.good.then(|| to_load(&ran.output)))
    }

    /// `args` (an `install` or `upgrade`) with what it needs from the sources: loaded first, then
    /// installed without the network. `fresh`: the lists are loaded anew in any case. Says how many
    /// files it loaded; `step` hears the percent of the work.
    pub fn with_sources(
        &self,
        args: &[&str],
        fresh: bool,
        step: &dyn Fn(u8),
    ) -> Result<usize, Failure> {
        let mut missing = if fresh { None } else { self.missing(args)? };
        if missing.is_none() {
            self.online(&["update"])?;
            step(45);
            // with fresh lists the package manager still cannot: no such package, or a conflict
            missing = Some(self.missing(args)?.ok_or(Failure::Refused)?);
        }
        let files = missing.unwrap_or_default();
        if files > 0 {
            self.online(&[&["--download-only"], args].concat())?;
        }
        step(65);
        // (not with `--no-download`: apt then takes the person's file in the inbox by a wrong name)
        let done = self.offline(args);
        // what was loaded is in place (or useless): the area does not keep it
        let _ = self.offline(&["clean"]);
        done.map(|()| files)
    }

    /// The installed version of `package`, as the area's database has it.
    pub fn version(&self, package: &str) -> Option<String> {
        let program = ["/usr/bin/dpkg-query", "-W", "-f=${Version}", package];
        let program = program.map(str::to_owned).to_vec();
        let ran = self.cell(Mode::Inspect, false, program, ASK_LIMIT)?;
        let version = ran.output.trim().to_owned();
        let plain = !version.is_empty() && version.len() <= 64 && version.is_ascii();
        (ran.good && plain && !version.chars().any(char::is_control)).then_some(version)
    }
}

/// The files of `apt-get --print-uris` that come from the network (`'http…' name size digest`); a
/// `.deb` of the person in the inbox is a `file:` line.
fn to_load(output: &str) -> usize {
    let from_net = |l: &&str| l.starts_with("'http://") || l.starts_with("'https://");
    output.lines().filter(from_net).count()
}

/// The end of what the package manager said, for the system log (the surfaces show one line).
fn say(args: &[&str], ran: &Ran) {
    let tail: Vec<char> = ran.output.trim().chars().rev().take(600).collect();
    let tail: String = tail.into_iter().rev().collect();
    let net = if ran.no_net { " (no barrier)" } else { "" };
    eprintln!("foreign: apt-get {}{net}: {tail}", args.join(" "));
}

/// `apt-get` arguments that install `what` (a package name or a file in the inbox).
pub fn install_args(what: &str) -> [&str; 2] {
    ["install", what]
}

/// `apt-get` arguments of an update of the whole area: nothing is removed, new dependencies come.
pub const UPGRADE: [&str; 2] = ["--with-new-pkgs", "upgrade"];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_files_of_the_network_are_to_load() {
        let said = "'file:/run/inbox/package.deb' package.deb 100 \n\
                    'http://archive.ubuntu.com/ubuntu/pool/a.deb' a.deb 12 SHA256:00\n\
                    'https://example.org/b.deb' b.deb 12 SHA256:00\nReading package lists...\n";
        assert_eq!(to_load(said), 2);
        assert_eq!(to_load(""), 0);
    }

    #[test]
    fn a_failed_list_is_an_error_only_where_there_is_a_network() {
        let strict = "APT::Update::Error-Mode=any".to_owned();
        assert!(command(true, &["update"]).contains(&strict));
        let offline = command(false, &install_args("mousepad"));
        assert!(!offline.contains(&strict));
        assert_eq!(offline.last().map(String::as_str), Some("mousepad"));
        assert!(offline.contains(&"APT::Sandbox::User=root".to_owned()));
    }

    #[test]
    fn without_a_cell_nothing_is_loaded() {
        let apt = Apt {
            helper: Path::new("/nonexistent/helper"),
            area: Path::new("/nonexistent/area"),
            inbox: None,
        };
        assert!(!apt.has_network());
        assert_eq!(apt.version("mousepad"), None);
        let done = apt.with_sources(&install_args("mousepad"), true, &|_| {});
        assert_eq!(done, Err(Failure::Internal));
    }
}
