//! Erasing a removable drive and giving it a new, empty FAT file system.
//!
//! What "erased" means here, said plainly: with `wipe` every block the drive shows is
//! overwritten once with zeros and read back in samples; without it only the start and the
//! end are overwritten (the old file system is gone, its files' blocks are not). On a disk
//! with turning platters a full overwrite leaves nothing to recover. A USB stick, a memory
//! card or an SSD keeps spare blocks the system cannot reach, so remains of old data can
//! survive there even after a full overwrite; only the drive's own erase command or
//! encryption with a destroyed key closes that gap (docs/integration/volumes-format.md).

use std::io::{Read, Seek, SeekFrom, Write};

/// Bytes written at once.
const CHUNK: usize = 1 << 20;
/// What a quick format overwrites at the start and at the end.
const EDGE: u64 = 4 << 20;
/// The smallest drive formatted (below it FAT has no room).
pub const MIN_SIZE: u64 = 1 << 20;
/// The name a drive gets when the wanted one has no usable letter.
pub const DEFAULT_LABEL: &str = "ULTAR";

/// Why a drive was not formatted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormatError {
    /// Too small.
    TooSmall,
    /// Reading or writing the drive failed (pulled out, worn out, write-protected).
    Io,
    /// A block read back after the overwrite was not empty.
    NotErased,
    /// The new file system could not be made.
    Format,
}

/// The FAT name for `wanted`: its ASCII letters, digits, space, `-` and `_` in capitals, at
/// most 11; [`DEFAULT_LABEL`] when nothing is left.
pub fn label_of(wanted: &str) -> [u8; 11] {
    let mut out = [b' '; 11];
    let kept = wanted
        .trim()
        .bytes()
        .filter(|b| b.is_ascii_alphanumeric() || matches!(b, b' ' | b'-' | b'_'))
        .map(|b| b.to_ascii_uppercase());
    let mut n = 0;
    for (slot, byte) in out.iter_mut().zip(kept) {
        *slot = byte;
        n += 1;
    }
    if out[..n].iter().all(|b| *b == b' ') {
        out = [b' '; 11];
        out[..DEFAULT_LABEL.len()].copy_from_slice(DEFAULT_LABEL.as_bytes());
    }
    out
}

fn zero(
    drive: &mut (impl Write + Seek),
    from: u64,
    to: u64,
    done: &mut dyn FnMut(u64),
) -> Result<(), FormatError> {
    let zeros = vec![0u8; CHUNK];
    drive
        .seek(SeekFrom::Start(from))
        .map_err(|_| FormatError::Io)?;
    let mut at = from;
    while at < to {
        let n = (to - at).min(CHUNK as u64) as usize;
        drive.write_all(&zeros[..n]).map_err(|_| FormatError::Io)?;
        at += n as u64;
        done(at);
    }
    Ok(())
}

/// Reads blocks spread over the drive back: each must be empty.
fn check(drive: &mut (impl Read + Seek), size: u64) -> Result<(), FormatError> {
    let mut block = vec![0u8; 4096];
    let samples = 64u64;
    for i in 0..=samples {
        let at = ((size.saturating_sub(4096)) / samples * i) & !4095;
        drive
            .seek(SeekFrom::Start(at))
            .map_err(|_| FormatError::Io)?;
        let n = (size - at).min(4096) as usize;
        drive
            .read_exact(&mut block[..n])
            .map_err(|_| FormatError::Io)?;
        if block[..n].iter().any(|b| *b != 0) {
            return Err(FormatError::NotErased);
        }
    }
    Ok(())
}

/// Erases `drive` (`size` bytes) and makes an empty FAT file system named `label` on it.
/// `progress` gets the per cent done of the overwrite.
pub fn erase_and_format<D: Read + Write + Seek>(
    drive: &mut D,
    size: u64,
    label: &str,
    wipe: bool,
    progress: &mut dyn FnMut(u8),
) -> Result<(), FormatError> {
    if size < MIN_SIZE {
        return Err(FormatError::TooSmall);
    }
    if wipe {
        let mut last = 0u8;
        let mut done = |at: u64| {
            let percent = (at.saturating_mul(100) / size).min(100) as u8;
            if percent != last {
                last = percent;
                progress(percent);
            }
        };
        zero(drive, 0, size, &mut done)?;
        drive.flush().map_err(|_| FormatError::Io)?;
        check(drive, size)?;
    } else {
        let edge = EDGE.min(size);
        zero(drive, 0, edge, &mut |_| {})?;
        zero(drive, size - edge, size, &mut |_| {})?;
    }
    drive
        .seek(SeekFrom::Start(0))
        .map_err(|_| FormatError::Io)?;
    let options = fatfs::FormatVolumeOptions::new()
        .volume_label(label_of(label))
        .total_sectors(u32::try_from(size / 512).unwrap_or(u32::MAX));
    fatfs::format_volume(&mut *drive, options).map_err(|_| FormatError::Format)?;
    drive.flush().map_err(|_| FormatError::Io)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn dirty(size: usize) -> Cursor<Vec<u8>> {
        Cursor::new((0..size).map(|i| (i % 251) as u8 | 1).collect())
    }

    #[test]
    fn a_wiped_drive_holds_nothing_but_the_new_file_system() {
        let size = 40 << 20;
        let mut drive = dirty(size);
        let mut seen = Vec::new();
        erase_and_format(&mut drive, size as u64, "My stick é", true, &mut |p| {
            seen.push(p)
        })
        .unwrap();
        assert_eq!(seen.last(), Some(&100));
        assert!(seen.windows(2).all(|w| w[0] < w[1]));
        let bytes = drive.into_inner();
        // the new file system is recognised, with the name in FAT form
        let found = ultar_hal_linux::block::identify(&bytes[..2048]);
        assert_eq!(
            found.map(|f| f.0),
            Some(ultar_hal_linux::block::FsKind::Vfat)
        );
        let fs =
            fatfs::FileSystem::new(Cursor::new(bytes.clone()), fatfs::FsOptions::new()).unwrap();
        assert_eq!(fs.volume_label().trim_end(), "MY STICK");
        assert_eq!(
            fs.root_dir()
                .iter()
                .filter_map(Result::ok)
                .filter(|e| !e.file_name().is_empty())
                .count(),
            0
        );
        // nothing of the old content is left anywhere: only FAT's own tables are not zero
        let old = (0..size)
            .filter(|&i| bytes[i] == (i % 251) as u8 | 1)
            .count();
        assert!(old < size / 1000, "{old} bytes look like the old content");
        let non_zero = bytes.iter().filter(|b| **b != 0).count();
        assert!(non_zero < 64 * 1024, "{non_zero}");
    }

    #[test]
    fn a_quick_format_replaces_the_file_system_only() {
        let size = 40 << 20;
        let mut drive = dirty(size);
        erase_and_format(&mut drive, size as u64, "", false, &mut |_| {}).unwrap();
        let bytes = drive.into_inner();
        let fs =
            fatfs::FileSystem::new(Cursor::new(bytes.clone()), fatfs::FsOptions::new()).unwrap();
        assert_eq!(fs.volume_label().trim_end(), DEFAULT_LABEL);
        // the middle of the drive still holds the old blocks: a quick format is not an erase
        let middle = size / 2;
        assert_eq!(bytes[middle], (middle % 251) as u8 | 1);
    }

    #[test]
    fn names_and_refusals() {
        assert_eq!(&label_of("  صور  "), b"ULTAR      ");
        assert_eq!(&label_of("a/b\\c:*?d-e_f g h i"), b"ABCD-E_F G ");
        assert_eq!(
            erase_and_format(&mut dirty(1000), 1000, "", true, &mut |_| {}),
            Err(FormatError::TooSmall)
        );
        // a drive that says it is larger than it is: writing fails, nothing panics
        struct Short(Cursor<Vec<u8>>);
        impl Read for Short {
            fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
                self.0.read(b)
            }
        }
        impl Seek for Short {
            fn seek(&mut self, p: SeekFrom) -> std::io::Result<u64> {
                self.0.seek(p)
            }
        }
        impl Write for Short {
            fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
                if self.0.position() > 2 << 20 {
                    return Err(std::io::ErrorKind::WriteZero.into());
                }
                self.0.write(b)
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let mut short = Short(dirty(8 << 20));
        assert_eq!(
            erase_and_format(&mut short, 8 << 20, "", true, &mut |_| {}),
            Err(FormatError::Io)
        );
    }
}
