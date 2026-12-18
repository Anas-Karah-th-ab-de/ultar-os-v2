//! I/O ports of a bound device (`UPCI_PORT_IN`, `UPCI_PORT_OUT`, `UPCI_PORT_STR`): a device that
//! speaks through ports instead of memory registers (an IDE controller: its channels, in
//! compatibility mode at the fixed ports of the PC). The process gets no port rights of its own
//! (no `iopl`, no I/O bitmap): every access is a call that the kernel checks against the ports
//! of the bound device – its I/O BARs, and for an IDE controller in compatibility mode the fixed
//! ports of that channel. No other port of the machine is reachable.

use super::super::{EFAULT, EINVAL};
use super::{Bound, EPERM};
use crate::proc;
use crate::syscall::with;

/// `ioctl`: read a port; argument `port | width << 16` (width 1, 2 or 4); returns the value.
pub const UPCI_PORT_IN: u64 = 0x5550_4313;
/// `ioctl`: write a port; argument `port | width << 16 | value << 32`.
pub const UPCI_PORT_OUT: u64 = 0x5550_4314;
/// `ioctl`: 16-bit words through one port (a data register); argument: address of
/// `[port | out << 16, words, buffer]` (words 1..=[`MAX_WORDS`]).
pub const UPCI_PORT_STR: u64 = 0x5550_4315;
/// Words of one [`UPCI_PORT_STR`]: a sector.
pub const MAX_WORDS: u64 = 256;

/// The fixed ports of the two IDE channels in compatibility mode: command block, control port.
const COMPAT: [(u16, u16); 2] = [(0x1f0, 0x3f6), (0x170, 0x376)];

/// Whether the device has ports at all (an I/O BAR, or a channel in compatibility mode): only
/// then may its driver switch port decoding (command bit 0).
pub fn any(b: &Bound) -> bool {
    b.dev.bars.iter().flatten().any(|bar| bar.io && bar.size != 0) || (0..2).any(|ch| compat(b, COMPAT[ch].0 as u64, COMPAT[ch].0 as u64 + 1))
}

/// Whether `width` bytes at `port` belong to the device.
fn owns(b: &Bound, port: u64, width: u64) -> bool {
    let end = port + width;
    if !matches!(width, 1 | 2 | 4) || !port.is_multiple_of(width) || end > 0x1_0000 {
        return false;
    }
    let in_bar = b.dev.bars.iter().flatten().any(|bar| bar.io && bar.size != 0 && bar.addr <= port && end <= bar.addr + bar.size);
    in_bar || compat(b, port, end)
}

/// An IDE controller (class 01/01) with a channel in compatibility mode (bit 0 or 2 of its
/// interface byte clear): that channel's eight command ports and its control port.
fn compat(b: &Bound, port: u64, end: u64) -> bool {
    if (b.dev.class, b.dev.subclass) != (0x01, 0x01) {
        return false;
    }
    COMPAT.iter().enumerate().any(|(ch, &(cmd, ctrl))| {
        let native = b.dev.prog_if & (1 << (ch * 2)) != 0;
        let (cmd, ctrl) = (cmd as u64, ctrl as u64);
        !native && (cmd <= port && end <= cmd + 8 || ctrl <= port && end <= ctrl + 1)
    })
}

fn read(port: u16, width: u64) -> u32 {
    // SAFETY: `owns` checked that the port belongs to the device bound to this handle (its I/O BAR
    // or its compatibility channel); reading it touches no other device and no memory.
    unsafe {
        match width {
            1 => crate::arch::inb(port) as u32,
            2 => crate::arch::inw(port) as u32,
            _ => crate::arch::inl(port),
        }
    }
}

fn write(port: u16, width: u64, v: u32) {
    // SAFETY: as for `read`; the device's DMA is confined by its IOMMU domain whatever is written.
    unsafe {
        match width {
            1 => crate::arch::outb(port, v as u8),
            2 => crate::arch::outw(port, v as u16),
            _ => crate::arch::outl(port, v),
        }
    }
}

fn single(b: &Bound, arg: u64, out: bool) -> i64 {
    let (port, width) = (arg & 0xffff, arg >> 16 & 0xff);
    if arg >> 24 & 0xff != 0 || !out && arg >> 32 != 0 {
        return -EINVAL;
    }
    if !owns(b, port, width) {
        return -EPERM;
    }
    if out {
        write(port as u16, width, (arg >> 32) as u32);
        0
    } else {
        read(port as u16, width) as i64
    }
}

fn string(b: &Bound, arg: u64) -> i64 {
    let Some(a) = with(|p| proc::read_user(p.space(), arg, 24)).flatten() else { return -EFAULT };
    let word = |i: usize| u64::from_le_bytes([a[i * 8], a[i * 8 + 1], a[i * 8 + 2], a[i * 8 + 3], a[i * 8 + 4], a[i * 8 + 5], a[i * 8 + 6], a[i * 8 + 7]]);
    let (head, words, buf) = (word(0), word(1), word(2));
    let (port, out) = (head & 0xffff, head >> 16);
    if out > 1 || words == 0 || words > MAX_WORDS {
        return -EINVAL;
    }
    if !owns(b, port, 2) {
        return -EPERM;
    }
    let mut data = [0u8; MAX_WORDS as usize * 2];
    let data = &mut data[..words as usize * 2];
    if out == 1 {
        let Some(v) = with(|p| proc::read_user(p.space(), buf, data.len())).flatten() else { return -EFAULT };
        data.copy_from_slice(&v);
        for w in data.chunks_exact(2) {
            write(port as u16, 2, u16::from_le_bytes([w[0], w[1]]) as u32);
        }
        return 0;
    }
    for w in data.chunks_exact_mut(2) {
        w.copy_from_slice(&(read(port as u16, 2) as u16).to_le_bytes());
    }
    if with(|p| proc::write_user(p.space(), buf, data)).unwrap_or(false) {
        0
    } else {
        -EFAULT
    }
}

/// The port requests; `None` for any other.
pub fn ioctl(b: &Bound, req: u64, arg: u64) -> Option<i64> {
    Some(match req {
        UPCI_PORT_IN => single(b, arg, false),
        UPCI_PORT_OUT => single(b, arg, true),
        UPCI_PORT_STR => string(b, arg),
        _ => return None,
    })
}
