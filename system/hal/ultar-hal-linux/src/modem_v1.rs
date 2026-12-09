//! The boot channel of Samsung's `modem_v1` driver (Shannon CP, Galaxy A30: `/dev/umts_boot0`):
//! the commands of the boot sequence, the CP status, the firmware transfer and the security
//! request. Structures and numbers as in `drivers/misc/modem_v1/modem_prj.h` (packed); the
//! commands are legacy `_IO('o', nr)` numbers that nevertheless take a pointer argument.
//!
//! The only pointer handed to the kernel is `binary` of `struct modem_firmware`; it always
//! points to the borrowed chunk whose length is `len`, so the driver reads only that chunk.
#![allow(unsafe_code)]

use std::fs::File;
use std::io;
use std::os::fd::AsRawFd;

const fn io_o(nr: u32) -> u32 {
    (0x6f << 8) | nr
}

/// A command of the boot sequence without argument; the driver answers with an integer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Command {
    /// `IOCTL_MODEM_ON`.
    On = io_o(0x19),
    /// `IOCTL_MODEM_OFF`.
    Off = io_o(0x20),
    /// `IOCTL_MODEM_RESET`.
    Reset = io_o(0x21),
    /// `IOCTL_MODEM_BOOT_ON`.
    BootOn = io_o(0x22),
    /// `IOCTL_MODEM_BOOT_OFF`.
    BootOff = io_o(0x23),
    /// `IOCTL_MODEM_BOOT_DONE`.
    BootDone = io_o(0x24),
    /// `IOCTL_MODEM_STATUS`: the answer is the CP state (4 = online).
    Status = io_o(0x27),
    /// `IOCTL_MODEM_DL_START`.
    DownloadStart = io_o(0x28),
}

/// `IOCTL_MODEM_XMIT_BOOT`.
pub const XMIT_BOOT: u32 = io_o(0x40);
/// `IOCTL_SECURITY_REQ`.
pub const SECURITY_REQ: u32 = io_o(0x53);

/// `struct modem_firmware` (packed, 28 bytes).
#[repr(C, packed)]
struct ModemFirmware {
    binary: u64,
    size: u32,
    m_offset: u32,
    b_offset: u32,
    mode: u32,
    len: u32,
}

/// `struct modem_sec_req` (packed, 16 bytes).
#[repr(C, packed)]
struct ModemSecReq {
    mode: u32,
    size_boot: u32,
    size_main: u32,
    dummy: u32,
}

/// Where a firmware chunk goes ([`BootChannel::xmit_boot`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placement {
    /// Size of the whole stage the chunk belongs to.
    pub stage_size: u32,
    /// Offset of this chunk in CP memory.
    pub m_offset: u32,
    /// Source offset (as the original loader passes it).
    pub b_offset: u32,
    /// 0 = boot, 1 = dump.
    pub mode: u32,
}

/// The open boot channel.
#[derive(Debug)]
pub struct BootChannel<'a> {
    file: &'a File,
}

impl<'a> BootChannel<'a> {
    /// The boot channel behind `file` (an open `/dev/umts_boot0`).
    pub fn new(file: &'a File) -> Self {
        BootChannel { file }
    }

    fn call(&self, request: u32, arg: usize) -> i32 {
        // SAFETY: `request` is one of this module's `_IO('o', …)` numbers; `arg` is either 0 (the
        // commands ignore it) or the address of a local structure of the exact driver size that
        // outlives the call (see the callers).
        unsafe { libc::ioctl(self.file.as_raw_fd(), request as _, arg) }
    }

    /// Issues `command`; returns the driver's answer (negative: refused, see `last_os_error`).
    pub fn command(&self, command: Command) -> i32 {
        self.call(command as u32, 0)
    }

    /// Sends `chunk` of a firmware stage to `place` (`IOCTL_MODEM_XMIT_BOOT`); 0 on success.
    pub fn xmit_boot(&self, chunk: &[u8], place: Placement) -> io::Result<i32> {
        let len = u32::try_from(chunk.len()).map_err(|_| io::Error::from_raw_os_error(22))?;
        let firmware = ModemFirmware {
            binary: chunk.as_ptr() as u64,
            size: place.stage_size,
            m_offset: place.m_offset,
            b_offset: place.b_offset,
            mode: place.mode,
            len,
        };
        // `binary`/`len` describe `chunk` exactly, which is borrowed for the call; the driver
        // copies `len` bytes from it into CP memory and writes nothing back.
        Ok(self.call(XMIT_BOOT, std::ptr::addr_of!(firmware) as usize))
    }

    /// `IOCTL_SECURITY_REQ` with `mode` and the sizes of the BOOT and MAIN stages; 0 = ok.
    pub fn security_request(&self, mode: u32, size_boot: u32, size_main: u32) -> i32 {
        let request = ModemSecReq {
            mode,
            size_boot,
            size_main,
            dummy: 0,
        };
        self.call(SECURITY_REQ, std::ptr::addr_of!(request) as usize)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_structures_and_numbers_are_those_of_modem_prj_h() {
        assert_eq!(std::mem::size_of::<ModemFirmware>(), 28);
        assert_eq!(std::mem::size_of::<ModemSecReq>(), 16);
        assert_eq!(Command::Status as u32, 0x6f27);
        assert_eq!(Command::On as u32, 0x6f19);
        assert_eq!(XMIT_BOOT, 0x6f40);
        assert_eq!(SECURITY_REQ, 0x6f53);
    }

    #[test]
    fn a_regular_file_refuses_every_request() {
        let path = std::env::temp_dir().join(format!("hal-modem-{}", std::process::id()));
        std::fs::write(&path, b"").unwrap();
        let file = File::open(&path).unwrap();
        let ch = BootChannel::new(&file);
        assert!(ch.command(Command::Status) < 0);
        let place = Placement {
            stage_size: 4,
            m_offset: 0,
            b_offset: 0,
            mode: 0,
        };
        assert!(ch.xmit_boot(&[1, 2, 3, 4], place).unwrap() < 0);
        assert!(ch.security_request(0, 0, 0) < 0);
        let _ = std::fs::remove_file(&path);
    }
}
