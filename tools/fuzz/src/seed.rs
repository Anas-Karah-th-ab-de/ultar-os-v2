//! The start corpus: written by the targets themselves when `ULTAR_FUZZ_SEEDS` names a directory
//! (`tools/fuzz/run.sh`), so no binary volume has to live in the repository.

use std::path::PathBuf;

/// Writes the seeds of `target` (`make`) into `$ULTAR_FUZZ_SEEDS` as `seed-<target>-<n>`, those
/// that are not there yet; does nothing when the variable is not set.
pub fn write(target: &str, make: fn() -> Vec<Vec<u8>>) {
    let Some(dir) = std::env::var_os("ULTAR_FUZZ_SEEDS").map(PathBuf::from) else {
        return;
    };
    if let Err(e) = std::fs::create_dir_all(&dir) {
        eprintln!("ultar-fuzz: {}: {e}", dir.display());
        return;
    }
    for (n, bytes) in make().iter().enumerate() {
        let path = dir.join(format!("seed-{target}-{n}"));
        if !path.exists() {
            if let Err(e) = std::fs::write(&path, bytes) {
                eprintln!("ultar-fuzz: {}: {e}", path.display());
            }
        }
    }
}
