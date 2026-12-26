//! Copies of the person's files in the service's places. A file that cannot be read and a device
//! that cannot write are told apart ([`crate::fault`]).

use crate::detect::MAX_FILE;
use crate::fault::{Cause, Fault};
use std::fs::Permissions;
use std::io::{ErrorKind, Read, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::Path;

/// Copies `from` to `out`, at most `limit` bytes, and shows every piece to `seen`. A source that
/// cannot be read and a device that cannot write are told apart.
pub fn pour(
    from: &mut dyn Read,
    out: &mut dyn Write,
    limit: u64,
    seen: &mut dyn FnMut(&[u8]),
) -> Result<u64, Fault> {
    let mut buf = vec![0u8; 1 << 20];
    let mut done = 0u64;
    loop {
        let n = match from.read(&mut buf) {
            Ok(0) => return Ok(done),
            Ok(n) => n,
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            Err(e) => return Err(Fault::reading(&e)),
        };
        done += n as u64;
        if done > limit {
            return Err(Fault::new(Cause::Source, "longer than it may be"));
        }
        out.write_all(&buf[..n]).map_err(|e| Fault::writing(&e))?;
        seen(&buf[..n]);
    }
}

/// A new file `to`, `0644` whatever the umask (`OpenOptions::mode` is cut by it, 077 in the
/// service): a cell reads the inbox as nobody, and its root counts as nobody outside its own
/// mounts and could not open an archive that was `0600` (G1, 18.12.2026).
pub fn new_file(to: &Path) -> Result<std::fs::File, Fault> {
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o644)
        .open(to)
        .and_then(|file| {
            file.set_permissions(Permissions::from_mode(0o644))?;
            Ok(file)
        })
        .map_err(|e| Fault::writing(&e))
}

/// Copies at most `limit` bytes of an opened file to the new file `to`.
pub fn limited(from: &mut std::fs::File, to: &Path, limit: u64) -> Result<u64, Fault> {
    let mut out = new_file(to)?;
    let n = pour(from, &mut out, limit, &mut |_| {})?;
    out.sync_all().map_err(|e| Fault::writing(&e))?;
    Ok(n)
}

/// Copies an opened file (no more than [`MAX_FILE`], even if it grows meanwhile) as `name` into the
/// fresh directory `dir`, `0755` whatever the umask; after a fault the directory is gone.
pub fn into_fresh(from: &mut std::fs::File, dir: &Path, name: &str) -> Result<(), Fault> {
    let _ = std::fs::remove_dir_all(dir);
    let copied = std::fs::create_dir_all(dir)
        .and_then(|()| std::fs::set_permissions(dir, Permissions::from_mode(0o755)))
        .map_err(|e| Fault::writing(&e))
        .and_then(|()| limited(from, &dir.join(name), MAX_FILE));
    if copied.is_err() {
        let _ = std::fs::remove_dir_all(dir);
    }
    copied.map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reads a few bytes, then fails.
    struct Torn(usize);

    impl Read for Torn {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            if self.0 == 0 {
                return Err(std::io::Error::from_raw_os_error(5));
            }
            let n = self.0.min(buf.len());
            self.0 -= n;
            Ok(n)
        }
    }

    #[test]
    fn a_copy_tells_a_bad_source_from_a_device_that_cannot_write() {
        let mut full = std::fs::OpenOptions::new()
            .write(true)
            .open("/dev/full")
            .unwrap();
        let cause = |r: Result<u64, Fault>| r.map_err(|f| f.cause);
        let mut seen = 0;
        let mut count = |b: &[u8]| seen += b.len();
        let mut out = Vec::new();
        let three = pour(&mut &b"abc"[..], &mut out, 3, &mut count);
        assert_eq!(three, Ok(3));
        let long = pour(&mut &b"abcd"[..], &mut out, 3, &mut count);
        assert_eq!(cause(long), Err(Cause::Source));
        let written = pour(&mut &b"abc"[..], &mut full, 3, &mut count);
        assert_eq!(cause(written), Err(Cause::Device(28)));
        let read = pour(&mut Torn(7), &mut out, 100, &mut count);
        assert_eq!(cause(read), Err(Cause::Source));
        assert_eq!(seen, 3 + 7);
    }
}
