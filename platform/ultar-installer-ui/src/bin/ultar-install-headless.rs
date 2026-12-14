//! `ultar-install-headless` – the installation without a screen.
//!
//! ```text
//! ultar-install-headless --source PATH (--disk PATH=NAME [--disk …] | --disks-dir DIR) --spec FILE
//! ```
//! The same installation as `ultar-installer-ui`, with the same wizard and the same writing
//! engine, for tests on media without a display: the A/B gate (`tools/kern-test/ab-test.sh`).
//! It is a test tool and belongs to no product image. The choices come from a spec file (`ultar_installer_ui::headless`); the
//! target is erased only when the spec names it twice (`disk` and `erase`). On the Ultar
//! kernel's installation medium it runs like the graphical installer: as the installer's user
//! (840) with the right `raw_device` on `--source /dev/ultar/medium --disks-dir /dev/ultar/disk`
//! – it needs no compositor, no bus and no other right. It does not restart the machine.
//!
//! Lines on standard error (never a value from the spec): `[install-headless] step=…` for
//! every step of the wizard, `[install-headless] written N %`, then
//! `[install-headless] installed: A/B layout, N partitions, slot A active` or
//! `[install-headless] failed: …`. Exit status: 0 installed, 1 failure (nothing is written
//! before the wizard has confirmed), 2 usage.
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use ultar_installer_ui::headless::{self, disks_in, read_spec, Spec};

/// One line on standard error in a single write: the console is shared with the service manager and
/// the kernel, and a line written in pieces gets theirs in between (the gate reads these lines).
macro_rules! say {
    ($($arg:tt)*) => {{
        let mut line = format!($($arg)*);
        line.push('\n');
        let _ = std::io::Write::write_all(&mut std::io::stderr(), line.as_bytes());
    }};
}

struct Options {
    source: PathBuf,
    disks: Vec<(PathBuf, String)>,
    spec: PathBuf,
}

fn parse(mut args: impl Iterator<Item = String>) -> Option<Options> {
    let (mut source, mut spec, mut disks) = (None, None, Vec::new());
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--source" => source = Some(PathBuf::from(args.next()?)),
            "--spec" => spec = Some(PathBuf::from(args.next()?)),
            "--disks-dir" => disks.extend(disks_in(Path::new(&args.next()?))?),
            "--disk" => {
                let v = args.next()?;
                let (path, name) = v.split_once('=').unwrap_or((v.as_str(), v.as_str()));
                disks.push((path.into(), name.to_owned()));
            }
            _ => return None,
        }
    }
    Some(Options {
        source: source?,
        disks,
        spec: spec?,
    })
}

/// Installs; returns the number of partitions written.
fn install(o: Options) -> Result<usize, String> {
    let spec = Spec::parse(&read_spec(&o.spec)?).map_err(|e| format!("spec: {e}"))?;
    headless::install(&spec, o.source, &o.disks, &mut |line| {
        say!("[install-headless] {line}")
    })
}

fn main() -> ExitCode {
    let Some(options) = parse(std::env::args().skip(1)) else {
        say!(
            "usage: ultar-install-headless --source PATH (--disk PATH=NAME | --disks-dir DIR) --spec FILE"
        );
        return ExitCode::from(2);
    };
    match install(options) {
        Ok(parts) => {
            say!("[install-headless] installed: A/B layout, {parts} partitions, slot A active");
            ExitCode::SUCCESS
        }
        Err(reason) => {
            say!("[install-headless] failed: {reason}");
            ExitCode::FAILURE
        }
    }
}
