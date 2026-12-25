//! `launchtest --gross DIR`: a package larger than the launcher's whole memory group goes in over
//! the bus (OFFEN-PLAN 2.4 a). The launcher runs from its shipped service file, so the group and
//! its limit (64 MiB) are the device's; DIR, its data, has to lie on a disk – what lies in memory
//! counts for whoever wrote it. A second package twice as large must not need more: the kernel
//! holds one piece of a file on its way to the disk (32 MiB), the launcher nothing of a package.

use super::{Packages, Run, CALL, TESTAPP};
use std::path::Path;
use std::time::{Duration, Instant};
use ultar_bus::messages::launcher::{Install, Uninstall};
use ultar_bus::Client;

const APP: &str = "store.gross";
/// The one large file of each package, in MiB: more than the group's limit, and twice that.
const SIZES: [usize; 2] = [80, 160];
/// How much the second may add to the group's highest value.
const SLACK: u64 = 4 << 20;
/// Reading twice and writing once under full emulation.
const PATIENCE: Duration = Duration::from_secs(900);

/// The package with `mib` MiB, stored without compression (large in the file, quick to make).
fn package(run: &Run, packages: &Packages, mib: usize) -> Result<String, String> {
    let stored = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::none());
    let mut tb = tar::Builder::new(stored);
    let program = std::fs::read(run.bin.join(TESTAPP)).map_err(|e| e.to_string())?;
    for (name, bytes, mode) in [
        ("bin/app", program, 0o755),
        ("engine.bin", vec![7; mib << 20], 0o644),
    ] {
        let mut h = tar::Header::new_gnu();
        h.set_size(bytes.len() as u64);
        h.set_mode(mode);
        tb.append_data(&mut h, name, bytes.as_slice())
            .map_err(|e| e.to_string())?;
    }
    let payload = tb
        .into_inner()
        .and_then(|gz| gz.finish())
        .map_err(|e| e.to_string())?;
    let manifest = format!(
        "id = \"{APP}\"\nversion = \"1.{mib}\"\nkind = \"native\"\nname = \"app.{APP}.name\"\n\
         exec = \"/app/bin/app\"\nargs = [\"info\"]\n"
    );
    let out = run.data().join("gross.uap");
    ultar_pkg::sign_payload(manifest.as_bytes(), &payload, &out, &packages.store)?;
    Ok(out.display().to_string())
}

/// The text of `file` in the launcher's group.
fn group(file: &str) -> Result<String, String> {
    let group = Path::new(ultar_sys::machine::GROUP_ROOT).join("system/launcher");
    std::fs::read_to_string(group.join(file)).map_err(|e| format!("{file}: {e}"))
}

fn number(file: &str) -> Result<u64, String> {
    let text = group(file)?;
    text.trim().parse().map_err(|_| format!("{file}: {text:?}"))
}

/// Installs the package of `mib` MiB; returns the group's highest value so far.
fn one(run: &Run, packages: &Packages, admin: &Client, mib: usize) -> Result<u64, String> {
    let package = package(run, packages, mib)?;
    let (before, began) = (number("memory.peak")?, Instant::now());
    admin
        .call(&Install { package }, PATIENCE)
        .map_err(|e| format!("gross: install {mib} MiB: {e}"))?;
    let peak = number("memory.peak")?;
    println!(
        "LAUNCHER: package of {mib} MiB in {} s, the launcher's peak {} KiB (before {} KiB)",
        began.elapsed().as_secs(),
        peak >> 10,
        before >> 10
    );
    let blob = run.data().join("programs").join(APP).join("engine.bin");
    let size = std::fs::metadata(&blob).map_or(0, |m| m.len());
    if size != (mib as u64) << 20 {
        return Err(format!("gross: {} holds {size} bytes", blob.display()));
    }
    Ok(peak)
}

/// Installs both packages (the second is an update of the first), compares the group's highest
/// value with its limit, and removes the app.
pub fn all(run: &Run, packages: &Packages, admin: &Client) -> Result<(), String> {
    super::checks::wait_ready(admin)?;
    super::people::first(run, admin)?;
    let limit = number("memory.max")?;
    let first = one(run, packages, admin, SIZES[0])?;
    let second = one(run, packages, admin, SIZES[1])?;
    let refused = group("memory.events")?;
    let said = refused.replace('\n', " ");
    println!("LAUNCHER: limit {} KiB, {said}", limit >> 10);
    if limit >= (SIZES[0] as u64) << 20 || second + SLACK > limit || second > first + SLACK {
        return Err(format!("gross: peaks {first}, {second} of {limit}"));
    }
    if !refused.lines().any(|l| l == "max 0") {
        return Err(format!("gross: the group ran into its limit: {refused:?}"));
    }
    let app = APP.into();
    let removed = Uninstall {
        app,
        keep_data: false,
    };
    admin
        .call(&removed, CALL)
        .map(|_| ())
        .map_err(|e| format!("gross: uninstall {e}"))
}
