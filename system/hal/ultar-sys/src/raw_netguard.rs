//! The network barriers of the Ultar kernel (`prctl`), one way and inherited.

use super::{check, nr, raw};
use crate::Errno;

/// `prctl` option of the Ultar kernel: set the "internet only" barrier (one way, inherited).
const PR_ULTAR_NET_GUARD: usize = 0x554c_5202;
/// `prctl` option of the Ultar kernel: whether the barrier is set.
const PR_ULTAR_NET_GUARD_GET: usize = 0x554c_5203;

/// Sets the Ultar kernel's "internet only" barrier on this process and
/// every later child: no host loopback, no address of the device, no LAN,
/// broadcast or multicast; only the internet and the leased DNS servers on
/// port 53. There is no way back. Other kernels answer with an error.
pub fn ultar_net_guard() -> Result<(), Errno> {
    // SAFETY: the option takes no argument and only returns an integer.
    check(unsafe { raw(nr::PRCTL, [PR_ULTAR_NET_GUARD, 0, 0, 0, 0]) }).map(|_| ())
}

/// `prctl` option of the Ultar kernel: the barrier in its form "internet and the local network".
const PR_ULTAR_NET_GUARD_LAN: usize = 0x554c_5212;

/// Sets the Ultar kernel's barrier on this process and every later child in its wider form: the
/// internet and the private and link-local addresses of the local network (a printer, a NAS), but
/// nothing of this device, no broadcast, no multicast. A process behind the narrow barrier gets
/// `EPERM`; the way back to it ([`ultar_net_guard`]) stays open, the one to no barrier does not exist.
///
/// An older Ultar kernel answers 0 to an option it does not know: ask [`ultar_net_guarded_lan`]
/// afterwards.
pub fn ultar_net_guard_lan() -> Result<(), Errno> {
    // SAFETY: the option takes no argument and only returns an integer.
    check(unsafe { raw(nr::PRCTL, [PR_ULTAR_NET_GUARD_LAN, 0, 0, 0, 0]) }).map(|_| ())
}

/// Whether this process carries the barrier "internet and the local network".
pub fn ultar_net_guarded_lan() -> Result<bool, Errno> {
    // SAFETY: the option takes no argument and only returns an integer.
    check(unsafe { raw(nr::PRCTL, [PR_ULTAR_NET_GUARD_GET, 0, 0, 0, 0]) }).map(|v| v == 2)
}

/// Whether this process carries the "internet only" barrier.
pub fn ultar_net_guarded() -> Result<bool, Errno> {
    // SAFETY: the option takes no argument and only returns an integer.
    check(unsafe { raw(nr::PRCTL, [PR_ULTAR_NET_GUARD_GET, 0, 0, 0, 0]) }).map(|v| v == 1)
}

/// `prctl` option of the Ultar kernel: no internet sockets any more (one way, inherited).
const PR_ULTAR_NET_OFF: usize = 0x554c_5210;
/// `prctl` option of the Ultar kernel: whether the process has no network.
const PR_ULTAR_NET_OFF_GET: usize = 0x554c_5211;

/// Takes the network from this process and every later child on the Ultar
/// kernel: opening an internet socket fails with `EACCES` from now on (the
/// loopback included); Unix sockets stay. There is no way back.
///
/// An older Ultar kernel answers 0 to an option it does not know: ask
/// [`ultar_net_is_off`] afterwards.
pub fn ultar_net_off() -> Result<(), Errno> {
    // SAFETY: the option takes no argument and only returns an integer.
    check(unsafe { raw(nr::PRCTL, [PR_ULTAR_NET_OFF, 0, 0, 0, 0]) }).map(|_| ())
}

/// Whether this process has no network ([`ultar_net_off`]).
pub fn ultar_net_is_off() -> Result<bool, Errno> {
    // SAFETY: the option takes no argument and only returns an integer.
    check(unsafe { raw(nr::PRCTL, [PR_ULTAR_NET_OFF_GET, 0, 0, 0, 0]) }).map(|v| v == 1)
}
