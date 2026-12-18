//! The NPU bridge of a device handle (kernel: `svcdev/pci/npu.rs`): the driver process of an Intel
//! NPU announces it (`/dev/accel/accel0` is then served through it), fetches what the kernel asks
//! of the NPU and answers. The records are those of `ultar_intel_npu::wire`; this side only carries
//! them. Records are longer than 64 KiB (a mapping carries the runs of a whole buffer), so the
//! argument is the address of a descriptor `{buffer, length}`.

use crate::Device;
use std::io;
use std::os::fd::AsRawFd;

const UPCI_NPU_ATTACH: u64 = 0x5550_4329;
const UPCI_NPU_NEXT: u64 = 0x5550_432a;
const UPCI_NPU_DONE: u64 = 0x5550_432b;

/// Bit of [`Device::wait`]'s mask: a request waits ([`Device::npu_next`]).
pub const NPU_PENDING: u64 = 1 << 57;

impl Device {
    /// Announces the NPU: `/dev/accel/accel0` is served through this handle from now on.
    pub fn npu_attach(&self) -> io::Result<()> {
        self.ioctl(UPCI_NPU_ATTACH, 0).map(|_| ())
    }

    /// The next request of the kernel, copied into `buf`; `None` while none waits.
    pub fn npu_next(&self, buf: &mut [u8]) -> io::Result<Option<usize>> {
        let d = [buf.as_mut_ptr() as u64, buf.len() as u64];
        match self.ioctl(UPCI_NPU_NEXT, d.as_ptr() as u64) {
            Ok(n) => Ok(Some(n as usize)),
            Err(e) if e.raw_os_error() == Some(libc::EAGAIN) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Waits at most `ms` milliseconds for a request ([`NPU_PENDING`]) or another event of the
    /// handle: the mask of [`Device::wait`], `0` when the time ran out.
    pub fn npu_wait(&self, ms: i32) -> io::Result<u64> {
        let mut p = libc::pollfd {
            fd: self.file.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        // SAFETY: one pollfd that lives through the call.
        let n = unsafe { libc::poll(&mut p, 1, ms) };
        match n {
            0 => Ok(0),
            n if n < 0 => {
                let e = io::Error::last_os_error();
                match e.raw_os_error() {
                    Some(libc::EINTR) => Ok(0),
                    _ => Err(e),
                }
            }
            _ => self.wait(),
        }
    }

    /// The answer to a request.
    pub fn npu_done(&self, record: &[u8]) -> io::Result<()> {
        let d = [record.as_ptr() as u64, record.len() as u64];
        self.ioctl(UPCI_NPU_DONE, d.as_ptr() as u64).map(|_| ())
    }
}
