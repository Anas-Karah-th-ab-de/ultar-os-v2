//! The dynamic loader a program names (`PT_INTERP`). Pure – also compiled and tested on the host
//! (`tools/fuzz/kern`).

use alloc::string::String;

/// The loader's name in its segment (`offset`, `size` as the file gives them): the part that lies inside the file, up
/// to its first NUL byte, as Linux reads it. A program linked from parts that each name a loader has several names one
/// behind the other, and only the first one counts.
pub fn name(data: &[u8], offset: u64, size: u64) -> String {
    let from = usize::try_from(offset).unwrap_or(usize::MAX).min(data.len());
    let size = usize::try_from(size).unwrap_or(usize::MAX);
    let part = &data[from..from.saturating_add(size).min(data.len())];
    let end = part.iter().position(|&b| b == 0).unwrap_or(part.len());
    String::from_utf8_lossy(&part[..end]).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The segment of `/usr/bin/android-translation-layer`, 51 bytes: the name from the C library's start code and one
    /// more from a part of the program. Read to its end it named no file, and no Android app started (3.1).
    #[test]
    fn only_the_first_of_two_names_counts() {
        let mut file = alloc::vec![0x7fu8; 0x380];
        file.extend_from_slice(b"/lib64/ld-linux-x86-64.so.2\0\0\0\0\0/lib/ld-linux.so.2\0");
        file.extend_from_slice(b"\0\0\0\0=\0\0\0");
        assert_eq!(name(&file, 0x380, 0x33), "/lib64/ld-linux-x86-64.so.2");
    }

    #[test]
    fn a_name_with_and_without_its_nul_byte() {
        assert_eq!(name(b"..../lib/ld.so\0", 4, 11), "/lib/ld.so");
        assert_eq!(name(b"..../lib/ld.so", 4, 10), "/lib/ld.so");
    }

    #[test]
    fn a_segment_beyond_the_file_ends_with_it() {
        assert_eq!(name(b"..../lib/ld.so", 4, u64::MAX), "/lib/ld.so");
        assert_eq!(name(b"..../lib/ld.so", 99, 4), "");
        assert_eq!(name(b"..../lib/ld.so", u64::MAX, u64::MAX), "");
        assert_eq!(name(b"", 0, 0), "");
    }
}
