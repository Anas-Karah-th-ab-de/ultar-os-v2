//! Questions to one open event node, for callers that keep their own device list (the shell's
//! input and self test): its name, its key bitmap and the range of an absolute axis.
//!
//! Every request reads into a local buffer whose size is encoded in the opcode, so the kernel
//! never writes more than that buffer holds; `EVIOCGNAME` and `EVIOCGBIT` return how many bytes
//! they wrote.

use rustix::ioctl::{Ioctl, IoctlOutput, Opcode};
use std::ffi::c_void;
use std::fs::File;

/// Bytes of the key bitmap asked for (key codes up to 767).
pub const KEY_BITS_BYTES: usize = 96;
/// Bytes of the name asked for.
pub const NAME_BYTES: usize = 128;
/// Highest absolute axis code (`ABS_MAX`).
pub const ABS_MAX: u16 = 0x3f;

const fn ioc_read(nr: u32, len: usize) -> Opcode {
    (0x8000_0000 | ((len as u32) << 16) | (0x45 << 8) | nr) as Opcode
}

/// A reading request into `buf` with an opcode chosen at run time; the opcode's size field is
/// always `buf.len()` (see `read_into`), the output is the kernel's return value.
struct ReadInto<'a> {
    opcode: Opcode,
    buf: &'a mut [u8],
}

// SAFETY: `opcode` always encodes `buf.len()` as its size (only `read_into` builds this type),
// `as_ptr` points to `buf`, which stays mutably borrowed while the value lives, and
// `IS_MUTATING` is true because the kernel writes into it.
unsafe impl Ioctl for ReadInto<'_> {
    type Output = IoctlOutput;
    const IS_MUTATING: bool = true;

    fn opcode(&self) -> Opcode {
        self.opcode
    }

    fn as_ptr(&mut self) -> *mut c_void {
        self.buf.as_mut_ptr().cast()
    }

    // SAFETY: an `unsafe fn` of the trait; the output is the plain return value, the pointer
    // is not read.
    unsafe fn output_from_ptr(
        out: IoctlOutput,
        _extract_output: *mut c_void,
    ) -> rustix::io::Result<IoctlOutput> {
        Ok(out)
    }
}

/// `EVIOC*` read request `nr` of `buf.len()` bytes; returns the kernel's (non-negative) answer.
fn read_into(file: &File, nr: u32, buf: &mut [u8]) -> Option<usize> {
    if buf.len() >= 1 << 14 {
        return None;
    }
    let request = ReadInto {
        opcode: ioc_read(nr, buf.len()),
        buf,
    };
    // SAFETY: an `EVIOCG*` request whose size field is the length of the buffer it points to;
    // the kernel writes at most that many bytes (the `_IOC_SIZE` of the opcode) into it.
    let n = unsafe { rustix::ioctl::ioctl(file, request) }.ok()?;
    usize::try_from(n).ok()
}

/// The device's name (`EVIOCGNAME`), without trailing NULs and spaces; `None` when it has none.
pub fn name(file: &File) -> Option<String> {
    let mut buf = [0u8; NAME_BYTES];
    let n = read_into(file, 0x06, &mut buf)?.min(NAME_BYTES);
    let name = String::from_utf8_lossy(&buf[..n])
        .trim_end_matches('\0')
        .trim()
        .to_string();
    (!name.is_empty()).then_some(name)
}

/// The key bitmap (`EVIOCGBIT(EV_KEY)`); `None` when the device reports none.
pub fn key_bits(file: &File) -> Option<[u8; KEY_BITS_BYTES]> {
    let mut bits = [0u8; KEY_BITS_BYTES];
    let n = read_into(file, 0x20 + 1, &mut bits)?;
    (n > 0).then_some(bits)
}

/// Whether `bits` (from [`key_bits`]) has key `code`.
pub fn has_key(bits: &[u8; KEY_BITS_BYTES], code: u16) -> bool {
    bits.get(usize::from(code / 8))
        .is_some_and(|b| (b >> (code % 8)) & 1 == 1)
}

/// The raw `struct input_absinfo` of axis `code` (`EVIOCGABS`): value, minimum, maximum, fuzz,
/// flat, resolution. `None` for a code above [`ABS_MAX`] or a device without the axis.
pub fn abs_info(file: &File, code: u16) -> Option<[i32; 6]> {
    if code > ABS_MAX {
        return None;
    }
    let mut raw = [0u8; 24];
    read_into(file, 0x40 + u32::from(code), &mut raw)?;
    let mut info = [0i32; 6];
    for (v, c) in info.iter_mut().zip(raw.chunks_exact(4)) {
        *v = i32::from_ne_bytes([c[0], c[1], c[2], c[3]]);
    }
    Some(info)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_opcodes_are_the_ones_of_input_h() {
        assert_eq!(ioc_read(0x06, NAME_BYTES) as u64, 0x8080_4506);
        assert_eq!(ioc_read(0x21, KEY_BITS_BYTES) as u64, 0x8060_4521);
        // EVIOCGABS(ABS_MT_POSITION_X) as the shell had it: 0x80184540 + code
        assert_eq!(ioc_read(0x40 + 0x35, 24) as u64, 0x8018_4540 + 0x35);
    }

    #[test]
    fn a_regular_file_answers_nothing() {
        let path = std::env::temp_dir().join(format!("hal-evq-{}", std::process::id()));
        std::fs::write(&path, b"").unwrap();
        let file = File::open(&path).unwrap();
        assert_eq!(name(&file), None);
        assert_eq!(key_bits(&file), None);
        assert_eq!(abs_info(&file, 0), None);
        assert_eq!(abs_info(&file, ABS_MAX + 1), None);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn key_bits_are_read_least_significant_first() {
        let mut bits = [0u8; KEY_BITS_BYTES];
        bits[115 / 8] |= 1 << (115 % 8);
        assert!(has_key(&bits, 115));
        assert!(!has_key(&bits, 114));
        assert!(!has_key(&bits, 2000));
    }
}
