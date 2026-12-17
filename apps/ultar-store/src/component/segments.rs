//! A large file in several pieces at once (like a download manager): each piece over its own
//! connection into its own file `<name>.part<i>`, continued after a break, then joined into
//! `<name>.part` while its SHA-256 is counted. One connection through the Ultar kernel brought
//! about a third of what the line gives (G1, 17.12.2026); several fill it.
//!
//! Only sources that can serve several reads at once take part ([`FileSource::parallel`]);
//! a source that cannot continue a file in the middle ([`FetchError::Status`]) makes the
//! caller fetch the file in one piece.

use super::fetch::{FileSource, Wanted};
use crate::online::FetchError;
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

/// Files from this size on are fetched in pieces.
pub const PARALLEL_MIN: u64 = 16 << 20;
/// How many pieces (connections) at once.
pub const PIECES: u64 = 4;

/// How fetching the pieces ended.
#[derive(Debug, PartialEq, Eq)]
pub enum Pieces {
    /// `<name>.part` holds the whole file and its digest is the wanted one.
    Joined,
    /// The source cannot serve a piece from the middle: fetch the file in one piece.
    NoRanges,
    /// A connection broke: the pieces stay and are continued next time.
    Broken,
    /// The person cancelled; the pieces stay.
    Cancelled,
    /// The joined file is not the wanted one (removed).
    Mismatch,
    /// The local files could not be written.
    Io,
}

/// The file of piece `i` of `name`.
pub fn piece_path(dir: &Path, name: &str, i: u64) -> PathBuf {
    dir.join(format!("{name}.part{i}"))
}

/// Removes the pieces of `name`.
pub fn remove_pieces(dir: &Path, name: &str) {
    for i in 0..PIECES {
        let _ = std::fs::remove_file(piece_path(dir, name, i));
    }
}

/// Start and length of piece `i` of a file of `size` bytes.
pub fn bounds(size: u64, i: u64) -> (u64, u64) {
    let step = size.div_ceil(PIECES);
    let start = (step * i).min(size);
    (start, step.min(size - start))
}

/// Writes one piece: at most `len` bytes; one more is refused (the source streams to the
/// end of the file), and the piece counts as complete when `done == len`.
struct PieceSink<'a> {
    file: std::fs::File,
    done: u64,
    len: u64,
    total: &'a AtomicU64,
    cancel: &'a AtomicBool,
}

impl Write for PieceSink<'_> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        if self.cancel.load(Ordering::Relaxed) {
            return Err(std::io::Error::other("cancelled"));
        }
        let room = self.len - self.done;
        if room == 0 {
            return Err(std::io::Error::other("piece complete"));
        }
        let take = buf.len().min(usize::try_from(room).unwrap_or(usize::MAX));
        let n = self.file.write(&buf[..take])?;
        self.done += n as u64;
        self.total.fetch_add(n as u64, Ordering::Relaxed);
        Ok(n)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.file.flush()
    }
}

/// One piece fetched (or continued) to its end.
fn fetch_piece(
    source: &(dyn FileSource + Sync),
    path: &Path,
    name: &str,
    (start, len): (u64, u64),
    total: &AtomicU64,
    cancel: &AtomicBool,
) -> Pieces {
    let mut have = std::fs::metadata(path).map_or(0, |m| m.len());
    if have > len {
        let _ = std::fs::remove_file(path);
        have = 0;
    }
    total.fetch_add(have, Ordering::Relaxed);
    if have == len {
        return Pieces::Joined;
    }
    let Ok(file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    else {
        return Pieces::Io;
    };
    let mut sink = PieceSink {
        file,
        done: have,
        len,
        total,
        cancel,
    };
    let read = source.read_file(name, start + have, len - have, &mut sink);
    if cancel.load(Ordering::Relaxed) {
        return Pieces::Cancelled;
    }
    let complete = sink.done == len && sink.file.sync_all().is_ok();
    match read {
        // the refused byte after the end of the piece ends the stream as a write error
        _ if complete => Pieces::Joined,
        Ok(_) | Err(FetchError::TooLarge) => Pieces::Mismatch,
        Err(FetchError::Status(_)) => Pieces::NoRanges,
        Err(FetchError::Unreachable) => Pieces::Broken,
        Err(FetchError::Io) => Pieces::Io,
    }
}

/// Fetches the pieces of `want` at once into `dir`, then joins them into `part` while the
/// digest is counted. `progress` gets the fraction of the file, `cancel` stops every piece.
pub fn fetch_pieces(
    source: &(dyn FileSource + Sync),
    dir: &Path,
    part: &Path,
    want: &Wanted<'_>,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(f32),
) -> Pieces {
    let total = AtomicU64::new(0);
    let ended = AtomicU64::new(0);
    let results: Vec<Pieces> = std::thread::scope(|s| {
        let handles: Vec<_> = (0..PIECES)
            .map(|i| {
                let (total, ended) = (&total, &ended);
                let path = piece_path(dir, want.name, i);
                s.spawn(move || {
                    let r = fetch_piece(
                        source,
                        &path,
                        want.name,
                        bounds(want.size, i),
                        total,
                        cancel,
                    );
                    // a piece that failed leaves the others running; the next try continues
                    // whatever is missing
                    ended.fetch_add(1, Ordering::Relaxed);
                    r
                })
            })
            .collect();
        let mut shown = u64::MAX;
        while ended.load(Ordering::Relaxed) < PIECES {
            let percent = total.load(Ordering::Relaxed) * 100 / want.size.max(1);
            if percent != shown {
                shown = percent;
                progress(percent.min(100) as f32 / 100.0);
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        handles
            .into_iter()
            .map(|h| h.join().unwrap_or(Pieces::Io))
            .collect()
    });
    if cancel.load(Ordering::Relaxed) || results.contains(&Pieces::Cancelled) {
        return Pieces::Cancelled;
    }
    for worst in [
        Pieces::Io,
        Pieces::NoRanges,
        Pieces::Mismatch,
        Pieces::Broken,
    ] {
        if results.contains(&worst) {
            if worst == Pieces::Mismatch {
                remove_pieces(dir, want.name);
            }
            return worst;
        }
    }
    progress(1.0);
    join(dir, part, want)
}

/// Joins the pieces into `part` (in order) while the digest is counted; the pieces go.
fn join(dir: &Path, part: &Path, want: &Wanted<'_>) -> Pieces {
    let _ = std::fs::remove_file(part);
    let Ok(mut out) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(part)
    else {
        return Pieces::Io;
    };
    let mut hash = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    let mut done = 0u64;
    for i in 0..PIECES {
        let Ok(mut piece) = std::fs::File::open(piece_path(dir, want.name, i)) else {
            return Pieces::Io;
        };
        loop {
            let n = match piece.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => n,
                Err(_) => return Pieces::Io,
            };
            hash.update(&buf[..n]);
            if out.write_all(&buf[..n]).is_err() {
                return Pieces::Io;
            }
            done += n as u64;
        }
    }
    if out.sync_all().is_err() {
        return Pieces::Io;
    }
    drop(out);
    let digest = hex::encode(hash.finalize());
    remove_pieces(dir, want.name);
    if done != want.size || !digest.eq_ignore_ascii_case(want.sha256) {
        let _ = std::fs::remove_file(part);
        return Pieces::Mismatch;
    }
    Pieces::Joined
}

#[cfg(test)]
mod tests {
    use super::super::fetch::FolderSource;
    use super::*;

    /// A folder served like the store server: several reads at once, ranges if `ranges`.
    struct Server<'a>(FolderSource<'a>, bool);
    impl FileSource for Server<'_> {
        fn read_file(
            &self,
            name: &str,
            from: u64,
            max: u64,
            sink: &mut dyn Write,
        ) -> Result<u64, FetchError> {
            if from > 0 && !self.1 {
                return Err(FetchError::Status(200));
            }
            self.0.read_file(name, from, max, sink)
        }
    }

    fn world(tag: &str) -> (PathBuf, Vec<u8>, String) {
        let dir = std::env::temp_dir().join(format!("ultar-pieces-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("server")).unwrap();
        std::fs::create_dir_all(dir.join("downloads")).unwrap();
        let bytes: Vec<u8> = (0..(PARALLEL_MIN as usize + 12_345))
            .map(|i| (i * 31 % 251) as u8)
            .collect();
        std::fs::write(dir.join("server/a.tar.gz"), &bytes).unwrap();
        let sha = hex::encode(Sha256::digest(&bytes));
        (dir, bytes, sha)
    }

    #[test]
    fn a_large_file_comes_in_pieces_and_is_exact() {
        let (dir, bytes, sha) = world("ok");
        let server = dir.join("server");
        let source = Server(FolderSource(&server), true);
        let want = Wanted {
            name: "a.tar.gz",
            size: bytes.len() as u64,
            sha256: &sha,
        };
        let downloads = dir.join("downloads");
        // a piece from an earlier try is continued, not fetched again
        let (start, _) = bounds(want.size, 2);
        std::fs::write(
            piece_path(&downloads, want.name, 2),
            &bytes[start as usize..start as usize + 1000],
        )
        .unwrap();
        let part = downloads.join("a.tar.gz.part");
        let mut seen = Vec::new();
        let r = fetch_pieces(
            &source,
            &downloads,
            &part,
            &want,
            &AtomicBool::new(false),
            &mut |f| seen.push(f),
        );
        assert_eq!(r, Pieces::Joined);
        assert_eq!(std::fs::read(&part).unwrap(), bytes);
        assert_eq!(seen.last(), Some(&1.0));
        // only the joined file stays
        assert!((0..PIECES).all(|i| !piece_path(&downloads, want.name, i).exists()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_server_without_ranges_or_a_wrong_digest_is_said() {
        let (dir, bytes, sha) = world("no");
        let server = dir.join("server");
        let downloads = dir.join("downloads");
        let part = downloads.join("a.tar.gz.part");
        let want = Wanted {
            name: "a.tar.gz",
            size: bytes.len() as u64,
            sha256: &sha,
        };
        let no = AtomicBool::new(false);
        let r = fetch_pieces(
            &Server(FolderSource(&server), false),
            &downloads,
            &part,
            &want,
            &no,
            &mut |_| {},
        );
        assert_eq!(r, Pieces::NoRanges);
        let wrong = "0".repeat(64);
        let bad = Wanted {
            sha256: &wrong,
            ..want
        };
        let r = fetch_pieces(
            &Server(FolderSource(&server), true),
            &downloads,
            &part,
            &bad,
            &no,
            &mut |_| {},
        );
        assert_eq!(r, Pieces::Mismatch);
        assert!(!part.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_pieces_cover_the_file_once() {
        for size in [0u64, 1, 3, 4, 5, 1000, 16 << 20, (16 << 20) + 3] {
            let mut next = 0;
            for i in 0..PIECES {
                let (start, len) = bounds(size, i);
                assert_eq!(start, next.min(size), "size {size} piece {i}");
                next = start + len;
            }
            assert_eq!(next, size, "size {size}");
        }
    }
}
