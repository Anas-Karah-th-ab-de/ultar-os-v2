//! The narrowest life of a process: it reads what stands in its pipes, computes and writes its
//! answer. No file, no socket, no other process, no signal, no device – for a program of others
//! that reads text anybody may have written (the speech output reads the screen aloud,
//! OFFEN-PLAN 1.5).
//!
//! A list of the few calls that are left ([`crate::seccomp::allow_only`] is its sibling for a
//! program that also has threads); every other one fails with `EPERM`. On the Ultar kernel its own
//! filter does it (`ultar_sysfilter::ROHR`), on Linux a seccomp program, on every architecture. `execve` stays allowed, because the list
//! goes on before the program starts, and leads nowhere: what it starts lives under the same list
//! and can open neither its libraries nor anything else. So only a program without libraries that
//! carries its data in itself can be started this way.

use crate::{raw, seccomp, Errno};

/// The calls that are left (`ultar_sysfilter::ROHR` names them), by the numbers of this machine.
#[cfg(target_arch = "x86_64")]
fn left() -> Vec<u32> {
    let numbers = ultar_sysfilter::ROHR.iter();
    numbers.map(|n| u32::from(*n)).collect()
}

/// The same calls by their numbers on aarch64 (`arch_prctl` does not exist there).
#[cfg(target_arch = "aarch64")]
fn left() -> Vec<u32> {
    vec![
        57, 62, 63, 64, 65, 66, 80, 93, 94, 96, 98, 99, 134, 135, 139, 214, 215, 216, 221, 222,
        226, 278, 293,
    ]
}

/// The same calls by their numbers on 32-bit ARM, with the older and newer forms the C library
/// uses there (`_llseek`, `mmap2`, `sigreturn`, `fstat64`, `futex_time64`) and `set_tls`.
#[cfg(target_arch = "arm")]
fn left() -> Vec<u32> {
    vec![
        1, 3, 4, 6, 11, 19, 45, 91, 119, 125, 140, 145, 146, 163, 173, 174, 175, 192, 197, 240,
        248, 256, 338, 384, 398, 422, 0xf_0005,
    ]
}

/// From now on this process, and whatever it starts, only reads, computes and writes (see the
/// module documentation); never taken back. Needs [`crate::set_no_new_privileges`] first and is
/// the last step before the program starts – nothing else can be given up afterwards.
///
/// An error means that the list does not hold: nothing may be started then.
pub fn only() -> Result<(), Errno> {
    // the Ultar kernel answers this question, any other kernel gives an error; one that answers it
    // knows the call after it too. (It cannot be asked again afterwards: that call is not left.)
    if raw::ultar_syscalls_filtered().is_ok() {
        let left = ultar_sysfilter::Filter::KEINER.mit_liste(ultar_sysfilter::ROHR);
        return raw::ultar_syscall_limit(&left);
    }
    if !seccomp::available() {
        return Err(Errno::ENOSYS);
    }
    raw::seccomp_set_filter(&seccomp::pass(&left()).ok_or(Errno::EINVAL)?)
}

#[cfg(test)]
#[path = "pipe_tests.rs"]
mod tests;
