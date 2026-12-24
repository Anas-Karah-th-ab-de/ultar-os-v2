//! `launchtest --gross DIR`: a package larger than the launcher's whole memory group goes in over
//! the bus (OFFEN-PLAN 2.4 a). The launcher runs from its shipped service file, so the group and
//! its limit (64 MiB) are the device's; DIR, its data, has to lie on a disk – what lies in memory
//! counts for whoever wrote it.

use super::{Packages, Run, CALL, TESTAPP};
use std::path::Path;
use std::time::{Duration, Instant};
use ultar_bus::messages::launcher::{Install, Uninstall};
use ultar_bus::Client;

const APP: &str = "store.gross";
/// The one large file of the package.
const SIZE: usize = 80 << 20;
/// Reading twice and writing once under full emulation.
const PATIENCE: Duration = Duration::from_secs(900);

/// The package, its payload stored without compression (large in the file, quick to make).
fn package(run: &Run, packages: &Packages) -> Result<String, String> {
    let stored = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::none());
    let mut tb = tar::Builder::new(stored);
    let program = std::fs::read(run.bin.join(TESTAPP)).map_err(|e| e.to_string())?;
    for (name, bytes, mode) in [
        ("bin/app", program, 0o755),
        ("engine.bin", vec![7; SIZE], 0o644),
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
        "id = \"{APP}\"\nversion = \"1.0.0\"\nkind = \"native\"\nname = \"app.{APP}.name\"\n\
         exec = \"/app/bin/app\"\nargs = [\"info\"]\n"
    );
    let out = run.data().join("gross.uap");
    ultar_pkg::sign_payload(manifest.as_bytes(), &payload, &out, &packages.store)?;
    Ok(out.display().to_string())
}

/// The number in `file` of the launcher's group (`max`: no limit).
fn number(file: &str) -> Result<u64, String> {
    let group = Path::new(ultar_sys::machine::GROUP_ROOT).join("system/launcher");
    let text = std::fs::read_to_string(group.join(file)).map_err(|e| format!("{file}: {e}"))?;
    text.trim().parse().map_err(|_| format!("{file}: {text:?}"))
}

/// Installs the package, compares the group's highest value with its limit, and removes it.
pub fn all(run: &Run, packages: &Packages, admin: &Client) -> Result<(), String> {
    super::checks::wait_ready(admin)?;
    let package = package(run, packages)?;
    let (before, began) = (number("memory.peak")?, Instant::now());
    admin
        .call(&Install { package }, PATIENCE)
        .map_err(|e| format!("gross: install {e}"))?;
    let (peak, limit) = (number("memory.peak")?, number("memory.max")?);
    println!(
        "LAUNCHER: package of {} MiB in {} s, the launcher's peak {} KiB (before {} KiB) of {} KiB",
        SIZE >> 20,
        began.elapsed().as_secs(),
        peak >> 10,
        before >> 10,
        limit >> 10
    );
    if limit >= SIZE as u64 || peak > limit / 4 * 3 {
        return Err(format!("gross: peak {peak} of {limit}"));
    }
    let blob = run.data().join("programs").join(APP).join("engine.bin");
    let size = std::fs::metadata(&blob).map_or(0, |m| m.len());
    if size != SIZE as u64 {
        return Err(format!("gross: {} holds {size} bytes", blob.display()));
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
