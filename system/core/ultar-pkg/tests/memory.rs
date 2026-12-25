//! OFFEN-PLAN 2.4: showing, checking and installing a package needs no memory for its payload.
//! All three run in a process of their own; the largest size the kernel recorded for it
//! (`VmHWM`) has a bound far below the package.

use std::path::Path;
use std::process::Command;

/// The one file of the package. It is stored without compression, so the payload in the file is
/// as large.
const LARGE: usize = 32 << 20;
/// Most the installing process may ever hold, its program and the libraries included.
const BOUND_KIB: u64 = 12 << 10;
/// Set for the installing process: the directory with the package and its key.
const CHILD: &str = "ULTAR_PKG_MEMORY_DIR";

/// A package of [`LARGE`] bytes in `dir`, signed with the key in `dir/trusted`.
fn build(dir: &Path) {
    let (private, public) = ultar_pkg::keygen();
    std::fs::create_dir(dir.join("trusted")).unwrap();
    std::fs::write(dir.join("trusted/acme.ed25519"), public).unwrap();
    let stored = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::none());
    let mut tb = tar::Builder::new(stored);
    let mut h = tar::Header::new_gnu();
    h.set_size(LARGE as u64);
    h.set_mode(0o644);
    tb.append_data(&mut h, "engine.bin", vec![7u8; LARGE].as_slice())
        .unwrap();
    let payload = tb.into_inner().unwrap().finish().unwrap();
    let manifest = "id = \"acme.big\"\nname = \"Big\"\nversion = \"1.0\"\nkind = \"data\"\n";
    let uap = dir.join("big.uap");
    ultar_pkg::sign_payload(manifest.as_bytes(), &payload, &uap, &private).unwrap();
}

/// The largest size of this process so far, in KiB (`None`: this kernel does not say).
fn peak_kib() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let line = status.lines().find(|l| l.starts_with("VmHWM:"))?;
    line.split_whitespace().nth(1)?.parse().ok()
}

fn install(dir: &Path) {
    let (uap, trusted) = (dir.join("big.uap"), dir.join("trusted"));
    assert_eq!(ultar_pkg::info(&uap).unwrap().id, "acme.big");
    ultar_pkg::verify(&uap, &trusted).unwrap();
    ultar_pkg::install_at(&uap, &trusted, &dir.join("root")).unwrap();
    println!("\nPEAK {}", peak_kib().map_or(-1, |k| k as i64));
}

#[test]
fn a_large_package_is_installed_in_little_memory() {
    if let Some(dir) = std::env::var_os(CHILD) {
        return install(Path::new(&dir));
    }
    let dir = tempfile::tempdir().unwrap();
    build(dir.path());
    let run = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "a_large_package_is_installed_in_little_memory"])
        .arg("--nocapture")
        .env(CHILD, dir.path())
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&run.stdout);
    assert!(run.status.success(), "{run:?}");
    let blob = dir.path().join("root/data/ultar/apps/acme.big/engine.bin");
    assert_eq!(std::fs::metadata(blob).unwrap().len(), LARGE as u64);
    let peak: i64 = said
        .lines()
        .find_map(|l| l.strip_prefix("PEAK "))
        .and_then(|n| n.parse().ok())
        .unwrap();
    let Ok(peak) = u64::try_from(peak) else {
        eprintln!("NICHT GEPRÜFT: dieser Kern nennt keinen Spitzenwert (VmHWM)");
        return;
    };
    println!("package {} KiB, peak {peak} KiB", LARGE >> 10);
    assert!(peak < BOUND_KIB, "the installation held {peak} KiB");
}
