//! The DRM requests of one emulated render node: decodes the argument structures, calls the
//! emulation, writes the answers back.

use crate::emu::{Backend, Emulator, Errno};
use crate::lima;

/// Name, date and description the emulated node gives in `DRM_IOCTL_VERSION`. Version 1.0:
/// Mesa then uses fixed-size tile heaps (the vendor driver cannot grow them).
pub const NAME: &[u8] = b"lima";
pub const DATE: &[u8] = b"20191231";
pub const DESC: &[u8] = b"Ultar Mali-400 over the vendor driver";

unsafe fn rd<T: Copy>(arg: *mut u8) -> T {
    // SAFETY (caller): `arg` points at a `T` the caller owns.
    unsafe { std::ptr::read_unaligned(arg.cast::<T>()) }
}
unsafe fn wr<T>(arg: *mut u8, v: T) {
    // SAFETY (caller): as `rd`.
    unsafe { std::ptr::write_unaligned(arg.cast::<T>(), v) }
}

unsafe fn copy_str(dst: *mut u8, cap: usize, s: &[u8]) {
    if !dst.is_null() && cap > 0 {
        // SAFETY (caller): `dst` has room for `cap` bytes.
        unsafe { std::ptr::copy_nonoverlapping(s.as_ptr(), dst, cap.min(s.len())) };
    }
}

unsafe fn slice<'a, T>(ptr: u64, n: u32) -> &'a [T] {
    if n == 0 || ptr == 0 {
        &[]
    } else {
        // SAFETY (caller): the user pointer holds `n` values.
        unsafe { std::slice::from_raw_parts(ptr as usize as *const T, n as usize) }
    }
}

/// Handles one request. `arg` is the caller's argument pointer.
///
/// # Safety
/// `arg` must point at the structure that `req` names, as for the real `ioctl`.
pub unsafe fn ioctl<B: Backend>(e: &Emulator<B>, req: u32, arg: *mut u8) -> Result<(), Errno> {
    // SAFETY: throughout, `arg` is the structure the request names (function contract).
    unsafe {
        // Newer libdrm sends `drm_syncobj_handle` with a timeline point (24 bytes); the first 16
        // bytes are the same, so these are matched without their size.
        let req = match lima::nr(req) {
            0x64c1 => lima::IOCTL_SYNCOBJ_HANDLE_TO_FD,
            0x64c2 => lima::IOCTL_SYNCOBJ_FD_TO_HANDLE,
            _ => req,
        };
        match req {
            r if r == lima::version_request() => {
                let mut v: lima::DrmVersion = rd(arg);
                v.version_major = 1;
                v.version_minor = 0;
                v.version_patchlevel = 0;
                copy_str(v.name, v.name_len, NAME);
                copy_str(v.date, v.date_len, DATE);
                copy_str(v.desc, v.desc_len, DESC);
                v.name_len = NAME.len();
                v.date_len = DATE.len();
                v.desc_len = DESC.len();
                wr(arg, v);
            }
            lima::IOCTL_LIMA_GET_PARAM => {
                let mut p: lima::GetParam = rd(arg);
                p.value = e.get_param(p.param)?;
                wr(arg, p);
            }
            lima::IOCTL_LIMA_CTX_CREATE => wr(
                arg,
                lima::CtxCreate {
                    id: e.ctx_create(),
                    pad: 0,
                },
            ),
            lima::IOCTL_LIMA_CTX_FREE => {}
            lima::IOCTL_LIMA_GEM_CREATE => {
                let mut c: lima::GemCreate = rd(arg);
                c.handle = e.gem_create(c.size, c.flags)?;
                wr(arg, c);
            }
            lima::IOCTL_LIMA_GEM_INFO => {
                let mut i: lima::GemInfo = rd(arg);
                (i.va, i.offset) = e.gem_info(i.handle)?;
                wr(arg, i);
            }
            lima::IOCTL_GEM_CLOSE => e.gem_close(rd::<lima::GemClose>(arg).handle)?,
            lima::IOCTL_LIMA_GEM_SUBMIT => {
                let s: lima::GemSubmit = rd(arg);
                let bos: &[lima::SubmitBo] = slice(s.bos, s.nr_bos);
                let frame: &[u8] = slice(s.frame, s.frame_size);
                e.submit(s.pipe, bos, frame, s.in_sync, s.out_sync)?;
            }
            lima::IOCTL_LIMA_GEM_WAIT => {
                let w: lima::GemWait = rd(arg);
                e.wait_bo(w.handle, w.op & lima::GEM_WAIT_WRITE != 0, w.timeout_ns)?;
            }
            lima::IOCTL_PRIME_FD_TO_HANDLE => {
                let mut p: lima::PrimeHandle = rd(arg);
                p.handle = e.prime_fd_to_handle(p.fd)?;
                wr(arg, p);
            }
            lima::IOCTL_PRIME_HANDLE_TO_FD => {
                let mut p: lima::PrimeHandle = rd(arg);
                p.fd = e.prime_handle_to_fd(p.handle)?;
                wr(arg, p);
            }
            lima::IOCTL_SYNCOBJ_CREATE => {
                let mut c: lima::SyncobjCreate = rd(arg);
                c.handle = e.syncobj_create(c.flags & lima::SYNCOBJ_CREATE_SIGNALED != 0);
                wr(arg, c);
            }
            lima::IOCTL_SYNCOBJ_DESTROY => {
                e.syncobj_destroy(rd::<lima::SyncobjDestroy>(arg).handle)?
            }
            lima::IOCTL_SYNCOBJ_WAIT => {
                let mut w: lima::SyncobjWait = rd(arg);
                let hs: &[u32] = slice(w.handles, w.count_handles);
                let all = w.flags & lima::SYNCOBJ_WAIT_FLAGS_WAIT_ALL != 0;
                w.first_signaled = e.syncobj_wait(hs, all, w.timeout_nsec)?;
                wr(arg, w);
            }
            lima::IOCTL_SYNCOBJ_RESET | lima::IOCTL_SYNCOBJ_SIGNAL => {
                let a: lima::SyncobjArray = rd(arg);
                e.syncobj_set(
                    slice(a.handles, a.count_handles),
                    req == lima::IOCTL_SYNCOBJ_SIGNAL,
                )?;
            }
            lima::IOCTL_SYNCOBJ_FD_TO_HANDLE => {
                let mut h: lima::SyncobjHandle = rd(arg);
                if h.flags & lima::SYNCOBJ_FD_TO_HANDLE_FLAGS_IMPORT_SYNC_FILE != 0 {
                    e.syncobj_import_sync_file(h.handle, h.fd)?;
                } else {
                    return Err(libc::EINVAL);
                }
                h.fd = -1;
                wr(arg, h);
            }
            // Exporting a sync file (EGL native fences, WebKit hands them to the UI process):
            // there is no kernel fence behind our sync objects, so the export waits for the
            // job and hands out a descriptor that already counts as signalled. Sharing the sync
            // object itself between processes is not offered.
            lima::IOCTL_SYNCOBJ_HANDLE_TO_FD => {
                let mut h: lima::SyncobjHandle = rd(arg);
                if h.flags & lima::SYNCOBJ_HANDLE_TO_FD_FLAGS_EXPORT_SYNC_FILE == 0 {
                    return Err(libc::EINVAL);
                }
                h.fd = e.syncobj_export_sync_file(h.handle)?;
                wr(arg, h);
            }
            lima::IOCTL_GET_CAP => return Err(libc::EINVAL),
            _ => return Err(libc::EINVAL),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::emu::tests::Fake;
    use std::sync::Arc;

    #[test]
    fn the_node_calls_itself_lima_1_0_in_both_passes() {
        let e = Emulator::new(Arc::new(Fake::default()));
        // libdrm first asks for the lengths, then fills buffers.
        let mut v = lima::DrmVersion {
            version_major: 9,
            version_minor: 9,
            version_patchlevel: 9,
            name_len: 0,
            name: std::ptr::null_mut(),
            date_len: 0,
            date: std::ptr::null_mut(),
            desc_len: 0,
            desc: std::ptr::null_mut(),
        };
        unsafe {
            ioctl(
                &e,
                lima::version_request(),
                (&mut v as *mut lima::DrmVersion).cast(),
            )
        }
        .unwrap();
        assert_eq!((v.version_major, v.version_minor, v.name_len), (1, 0, 4));
        let mut name = vec![0u8; v.name_len];
        v.name = name.as_mut_ptr();
        unsafe {
            ioctl(
                &e,
                lima::version_request(),
                (&mut v as *mut lima::DrmVersion).cast(),
            )
        }
        .unwrap();
        assert_eq!(name, b"lima");
    }

    #[test]
    fn create_info_submit_and_wait_through_requests() {
        let f = Arc::new(Fake::default());
        let e = Emulator::new(f.clone());
        let mut c = lima::GemCreate {
            size: 4096,
            ..Default::default()
        };
        unsafe {
            ioctl(
                &e,
                lima::IOCTL_LIMA_GEM_CREATE,
                (&mut c as *mut lima::GemCreate).cast(),
            )
        }
        .unwrap();
        let mut i = lima::GemInfo {
            handle: c.handle,
            ..Default::default()
        };
        unsafe {
            ioctl(
                &e,
                lima::IOCTL_LIMA_GEM_INFO,
                (&mut i as *mut lima::GemInfo).cast(),
            )
        }
        .unwrap();
        assert_eq!(u64::from(i.va), i.offset);
        let bos = [lima::SubmitBo {
            handle: c.handle,
            flags: lima::SUBMIT_BO_WRITE,
        }];
        let frame = lima::GpFrame {
            frame: [1, 2, 3, 4, 5, 6],
        };
        let mut s = lima::GemSubmit {
            pipe: lima::PIPE_GP,
            nr_bos: 1,
            frame_size: 24,
            bos: bos.as_ptr() as usize as u64,
            frame: &frame as *const lima::GpFrame as usize as u64,
            ..Default::default()
        };
        unsafe {
            ioctl(
                &e,
                lima::IOCTL_LIMA_GEM_SUBMIT,
                (&mut s as *mut lima::GemSubmit).cast(),
            )
        }
        .unwrap();
        assert_eq!(f.gp.lock().unwrap()[0].frame_registers, [1, 2, 3, 4, 5, 6]);
        f.finish(
            crate::uk::NOTIFICATION_GP_FINISHED,
            1,
            crate::uk::JOB_STATUS_END_SUCCESS,
        );
        let mut w = lima::GemWait {
            handle: c.handle,
            op: lima::GEM_WAIT_READ,
            timeout_ns: crate::emu::now_ns() + 2_000_000_000,
        };
        unsafe {
            ioctl(
                &e,
                lima::IOCTL_LIMA_GEM_WAIT,
                (&mut w as *mut lima::GemWait).cast(),
            )
        }
        .unwrap();
        let mut x = 0u64;
        assert_eq!(
            unsafe { ioctl(&e, 0xdead_beef, (&mut x as *mut u64).cast()) },
            Err(libc::EINVAL)
        );
    }
}
