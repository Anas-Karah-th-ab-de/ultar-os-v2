//! `ultar-hal-linux` – generic kernel backends of the HAL for the system services (area 3).
//!
//! The Ultar kernel and Linux name these interfaces the same way, so one backend serves
//! both; whatever a kernel does not offer is reported as absent ([`HalError::NotSupported`]
//! or an empty list), never imitated. This crate is the only place of the services where
//! `/sys`, `/proc` and `/dev` paths appear; every backend takes a root directory so tests
//! run against a prepared tree.
//!
//! | Backend | Kernel interface | Module |
//! |---|---|---|
//! | Battery, chargers, temperatures, sleep | `sys/class/power_supply`, `sys/class/thermal`, `sys/power/state` | [`power`] |
//! | Sound cards: volume and mute of the playback controls | `dev/snd/controlC*` (ALSA control ioctls) | [`sound`] |
//! | Network interfaces: wired link, speed, Wi-Fi interfaces; IPv4 and IPv6 addresses (Ultar kernel) | `sys/class/net` | [`net`], [`net_ipv6`] |
//! | Connections opened and packets sent so far | `/proc/self/net/snmp`, `snmp6` | [`net_counters`] |
//! | Removable drives: partitions, file system, label, mounting | `sys/block`, `dev/<name>` (superblocks), `mount(2)` | [`block`] |
//! | Disks of the Ultar kernel: removable or built in, the system's own, their nodes | `/sys/kernel/ultar/platten`, `/dev/ultar/platte/<name>` | [`disks`] |
//! | What a disk says about itself, and its own erase | `ioctl` on `/dev/ultar/platte/<name>` | [`care`] |
//! | Label of a file system from its bytes (ext4, FAT, exFAT, NTFS) | a partition's node | [`label`] |
//! | Encrypted partitions of the Ultar kernel: list, header, key | `/sys/kernel/ultar/laufwerke`, `/dev/ultar/wechsel/<name>` | [`encrypted`] |
//! | Kind of drive: USB, memory card or built in | `sys/block/*/removable`, the Ultar kernel's `/media` names | [`medium`] |
//! | Radio switches: Wi-Fi, Bluetooth, mobile, airplane mode | `sys/class/rfkill` (state), `dev/rfkill` (changes) | [`rfkill`] |
//! | Bluetooth controllers: list, raw HCI user channel (Linux only) | `sys/class/bluetooth`, `AF_BLUETOOTH` socket | [`bluetooth`] |
//! | Virtual keyboards and mice (Linux only) | `dev/uinput` | [`uinput`] |
//! | IPv4 address, netmask, flags, default route of an interface (socket ioctls) | `SIOCSIF*`, `SIOC{ADD,DEL}RT` | [`netif`] |
//! | Boot channel of Samsung's Shannon modem (Galaxy A30) | `dev/umts_boot0` (`modem_v1` ioctls) | [`modem_v1`] |
//! | Video capture (still pictures; camera probe in a child process) | `dev/video*` (V4L2 ioctls, `mmap`) | [`v4l2`] |
//! | Kernel log, restart with argument, hardware clock, interface up flag, ICMP echo, GNSS reset | `syslog(2)`, `reboot(2)`, `dev/rtc*`, `SIOC[GS]IFFLAGS`, raw socket, `dev/gnss_ipc` | [`kernel`] |
//! | Processes: signals, child set-up (group, namespaces, cgroup; user, kernel rights, `no_new_privs`), the Ultar kernel rights of this process, processes of a user, fork of a single-threaded process, CPU affinity, nice value, free space | `kill(2)`, `pre_exec`, `setns`/`unshare`, `prctl`, `/proc/<pid>/status`, `fork`, `sched_setaffinity`, `setpriority`, `statvfs` | [`process`] |
//! | Pseudo terminals of remote shells | `openpty(3)`, `TIOCSWINSZ`, `setsid`/`TIOCSCTTY` | [`pty`] |
//!
//! `unsafe` is denied everywhere but in `discard.rs` (two block-device ioctls whose argument
//! is a pointer to two `u64` on the stack, read only), `sound/ioctl.rs` (four ALSA control ioctls on
//! fixed-size buffers that hold no pointers), `sound/pcm_ioctl.rs` (four ALSA PCM ioctls, the
//! samples go through `read` and `write`), `bluetooth.rs` (the `sockaddr_hci` of the
//! user channel), `uinput.rs` (five ioctls with integer or no arguments), `v4l2.rs` (the V4L2
//! ioctls on local structures of the kernel sizes, the buffer mappings and the forked probe)
//! `netif.rs` (`ifreq` buffers and `libc`'s `rtentry`), `modem_v1.rs` (the boot channel's ioctls with packed local structures) `process.rs` (signals, `pre_exec` hooks, `prctl`, `fork`, affinity), `pty.rs` (`openpty`, the window size and the
//! controlling terminal of a child) and `kernel.rs` (the calls listed in its table row), each block with a `SAFETY` comment.
//! `sound/ioctl.rs` also has `ELEM_LIST` with an id array: its `space` comes from the slice length.
//!
//! [`HalError::NotSupported`]: ultar_hal::HalError::NotSupported
#![deny(clippy::unwrap_used, clippy::expect_used, missing_docs)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]
#![deny(unsafe_code)]

pub mod block;
pub mod bluetooth;
pub mod care;
pub mod discard;
pub mod disks;
pub mod encrypted;
pub mod kernel;
pub mod label;
pub mod medium;
pub mod modem_v1;
pub mod net;
pub mod net_counters;
pub mod net_ipv6;
pub mod netif;
pub mod power;
pub mod process;
pub mod pty;
pub mod rfkill;
pub mod sound;
mod sysfs;
pub mod uinput;
pub mod v4l2;

pub use power::LinuxPower;
pub use sound::{Card, CardControls, SoundCards};
