//! Target `rar`: RAR archives as `ultar-unrar` reads them for Files (`rarchive`, MIT, the archive
//! engine of rustyfiles; `apps/ultar-files/src/bin/ultar-unrar.rs`). The decoder has `unsafe` in its
//! inner loops, which is why it only runs in a process without rights; here it gets AddressSanitizer
//! and overflow checks.
//!
//! The input is an archive: opened without and with a password, listed, and unpacked into a sink
//! that counts and drops the bytes – with the bound the unpacker sets (a dictionary larger than
//! [`MAX_DICT`] is refused before decoding, as `ultar-unrar` refuses one larger than 1 GiB) and a
//! memory budget. The archive is written to a file of this process below the temporary directory
//! (the decoder opens archives by path).

use rarchive::{Archive, Entry, Sink};
use std::path::PathBuf;
use std::sync::OnceLock;

/// Largest dictionary decoded here (the fuzzer's memory limit is 512 MiB).
pub const MAX_DICT: u64 = 64 << 20;
/// Most bytes unpacked from one input (a small input must not run for long).
const MAX_OUT: u64 = 64 << 20;

fn path() -> &'static PathBuf {
    static P: OnceLock<PathBuf> = OnceLock::new();
    P.get_or_init(|| {
        std::env::temp_dir().join(format!("ultar-fuzz-rar-{}.rar", std::process::id()))
    })
}

/// Counts the unpacked bytes and stops past [`MAX_OUT`].
struct Count(u64);

impl Sink for Count {
    fn begin(&mut self, e: &Entry) -> std::io::Result<bool> {
        Ok(!e.is_dir && !e.is_link)
    }
    fn data(&mut self, bytes: &[u8]) -> std::io::Result<()> {
        self.0 = self.0.saturating_add(bytes.len() as u64);
        if self.0 > MAX_OUT {
            return Err(std::io::Error::other("bound"));
        }
        Ok(())
    }
    fn end(&mut self, _: &Entry) -> std::io::Result<()> {
        Ok(())
    }
}

/// Opens, lists and unpacks `data` as an archive.
pub fn run(data: &[u8]) {
    // only RAR reaches the decoder in Files (ultar-unrar checks the signature first)
    if data.len() < 7 || &data[..6] != b"Rar!\x1a\x07" || data[6] > 1 {
        return;
    }
    if std::fs::write(path(), data).is_err() {
        return;
    }
    for password in [None, Some("fuzz")] {
        let Ok(mut archive) = Archive::open_with_password(path(), password) else {
            continue;
        };
        archive.set_memory_budget(64 << 20);
        let names = archive
            .entries()
            .iter()
            .map(|e| e.name.len())
            .sum::<usize>();
        std::hint::black_box(names);
        if archive.entries().iter().any(|e| e.dict_size > MAX_DICT) {
            continue;
        }
        let _ = archive.extract(&mut Count(0));
    }
}

/// The seeds: a WinRAR 7.12 archive (RAR 5, solid, 245 blocks) and a RAR 4 PPMd archive with a
/// folder (from rarchive's tests, MIT; the same files the tests of Files use).
pub fn seeds() -> Vec<Vec<u8>> {
    vec![
        include_bytes!("../../../apps/ultar-files/tests/data/rar/many-blocks.rar").to_vec(),
        include_bytes!("../../../apps/ultar-files/tests/data/rar/ppmd.rar").to_vec(),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_seeds_unpack_whole() {
        for seed in seeds() {
            std::fs::write(path(), &seed).unwrap();
            let archive = Archive::open(path()).unwrap();
            let mut count = Count(0);
            archive.extract(&mut count).unwrap();
            assert!(count.0 > 100_000, "{}", count.0);
            run(&seed);
        }
    }
}
