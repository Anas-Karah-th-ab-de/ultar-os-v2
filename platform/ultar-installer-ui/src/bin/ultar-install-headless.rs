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

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use ultar_installer_ui::engine::{inspect, write, DiskInfo};
use ultar_installer_ui::headless::{self, disks_in, Spec, MAX_SPEC_BYTES};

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

/// The spec file's text (never more than a spec may be long, plus one byte to notice it).
fn read_spec(path: &Path) -> Result<String, String> {
    let mut text = String::new();
    std::fs::File::open(path)
        .map_err(|e| format!("spec: {}", e.kind()))?
        .take(MAX_SPEC_BYTES as u64 + 1)
        .read_to_string(&mut text)
        .map_err(|e| format!("spec: {}", e.kind()))?;
    Ok(text)
}

/// Installs; returns the number of partitions written.
fn install(o: Options) -> Result<usize, String> {
    let spec = Spec::parse(&read_spec(&o.spec)?).map_err(|e| format!("spec: {e}"))?;
    let disks: Vec<DiskInfo> = o
        .disks
        .iter()
        .filter_map(|(path, name)| inspect(path, name).ok())
        .collect();
    say!("[install-headless] disks offered: {}", disks.len());
    let mut report = |step| say!("[install-headless] step={step:?}");
    let (confirmation, plan) =
        headless::confirm(&spec, o.source, disks, &mut report).map_err(|e| e.to_string())?;
    let mut tenth = 0;
    let mut progress = |done: u64, total: u64| {
        let now = done.saturating_mul(10) / total.max(1);
        if now > tenth {
            tenth = now;
            say!("[install-headless] written {} %", now * 10);
        }
    };
    write::execute(&plan, &confirmation, &mut progress).map_err(|e| e.to_string())?;
    Ok(ultar_slots::install::parts(&plan.layout).count())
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
